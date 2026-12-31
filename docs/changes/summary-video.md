# Change: summary-video (spec, approved)

Status: APPROVED for round R1 by the owner on 2026-12-23 (decisions V1 to V5 and the build order, section 9). The two money decisions M1 and M2 (section 9) were confirmed on 2026-12-23; a live paid call still needs its own yes (AC-V30). The build started on 2026-12-23; plan, contracts and settled questions: `docs\changes\summary-video-plan.md`.
Lane: LARGE initiative in three rounds; R1 runs as STANDARD. Risk of R1: HIGH for two parts, which get a non-author review: the voice service (a paid outside service; text leaves the computer; section 5 points 7 and 19) and the route that receives the video from a headless browser (point 14). MEDIUM for the rest.
Workspace: the build runs in worktree `D:\Working\distill\.claude\worktrees\summary-video-d1ca85`, branch `claude/summary-video-d1ca85`, cut from the spec commit `f7a2fdf`; base `1a5c8e1` (origin/master, fetched again 2026-12-23, unchanged). Cargo build folder: `C:\Users\phant\AppData\Local\distill-build\summary-video` (`CARGO_TARGET_DIR`). Playwright port: `DISTILL_TEST_PORT=8811`. Tasks that run side by side use worktrees `D:\Working\distill-worktrees\summary-video-<task>`. The spec was written in worktree `vigorous-grothendieck-3f4044`. Evidence and resource ledger: `D:\Working\distill\.git\agent-workflow-state\summary-video\`.
Written 2026-12-23 by the lead from the code at `1a5c8e1`. Every sentence about today's behaviour names its source or says "not checked".

## 1. What runs today (sources)

| Fact | Source |
| --- | --- |
| A job makes one of two outputs, named by the text `output_format`: `page` or `lecture`. Any other value becomes `page`. | `engine\src\main.rs:1715`, `engine\src\pipeline.rs:1613` |
| The start page asks, in this order: what to make (two buttons), the slide look (for slides), the source, then Create. Below are the time estimate, the yes for paid AI ("I approve API requests for this page") and the options for this page. | `ui\index.html:84-102` |
| The app already asks in a small dialog before two actions on a finished deck: export and "add slides". | `ui\index.html:164`, `:203` |
| The checked analysis of a piece is saved as records. `knowledge_model` holds `main_question`, `main_conclusion` (with status, caveats, evidence), `overview_ids`, and units with `title`, `summary`, `explanation`, `kind`, `status`, `evidence`, `child_ids`. Evidence holds `quote` and `snippet_ids`. | `engine\src\schemas\knowledge_model.json` (keys read 2026-12-23) |
| Source snippets carry `start`, `end` and `timing_basis` (default "unknown"). Which value a text import with no times gets: not checked. | `engine\src\models.rs:189-204` |
| A deck's saved records can be read again with no AI call. | `engine\src\share.rs:39` (`deck_records`) |
| A job can already work on an existing piece and publish no new piece: the "add slides" job. It refuses a second job on the same deck and takes the yes for paid AI in its request. | `engine\src\main.rs:6255-6320`, `:6292`; `engine\src\worker.rs:159` |
| Paid text AI needs a yes for the job, or the standing setting `allow_paid_llm`. | `engine\src\main.rs:924` |
| The text AI can use the Gemini protocol with the person's key; the key is passed in, so tests never read the credential store. | `engine\src\providers.rs:1066-1128` |
| The picture service is the model for a paid service with its own Settings section: its price is recorded with each picture, and a call that was paid for is never repeated by the app. | `engine\src\illustration.rs:532`, `:835`, `:943`; `ui\index.html:299` |
| Speech-to-text has its own Settings section and keys. Whether the local speech engine gives a time for each word: not checked (a search of `engine\src\speech.rs` for "word" found nothing). | `ui\index.html:310` |
| The guidance for the app's AI is a set of short skill files in `skills\`, compiled into the engine and chosen by step. The slide step gets 7,615 bytes of it (4,956 + 1,443 + 1,216). | `engine\src\skills.rs:11-32`; byte counts by `wc -c`, 2026-12-23 |
| The analysis fingerprint uses a digest of the `visual-synthesis` skill files only. | `engine\src\skills.rs:7-9`, `engine\src\pipeline.rs:2941` |
| One selection map already exists: the chart map. One JSON file feeds the check, the schema and the AI input. | `engine\src\chart_map.rs:1-18`, `engine\src\chart_map.json` (5,136 bytes) |
| A design skill for agents is tracked in the repository: `slide-design`, with looks, a layout library, motion rules, galleries and a look checker. The app carries copies of its CSS. | `.claude\skills\slide-design\` (15 tracked files); `engine\assets\reader\slide-looks.css:1-5` |
| For slides the AI chooses only a structure name; the app draws it. | `skills\lecture-slides\SKILL.md` ("you choose only the structure") |
| The motion of `slide-design` runs on real time for a presenter's clicks. | `.claude\skills\slide-design\motion\MOTION.md:1-25` |
| The owner's own film skills are written for an agent that builds one film by hand: 19,012 to 75,658 bytes each. | `D:\Working\MeVideo Kit\skills\*\SKILL.md`, `wc -c`, 2026-12-23 |
| The owner's films use the Gemini voice "Charon" by default. It reads Vietnamese with English terms at about 2.7 words for each second of film. | `D:\Working\MeVideo Kit\dev\machine-anatomy\LESSONS.md:232`, `:971`; `CHANGES.md:288` |
| Seven deck looks exist, each with light and dark colour tokens and type stacks. Layout CSS reads only the tokens. | `engine\src\renderer.rs:325`; `engine\assets\reader\slide-looks.css:1-18` |
| A slide is a fixed 1280x720 stage. | `engine\assets\reader\lecture.css:95-96` |
| PDF and PNG export start a headless Edge or Chrome with plain flags, in a temporary profile, with `--disable-gpu`. There is no DevTools connection and no capture of a frame sequence. | `engine\src\slide_export.rs:71-115`, `:172-188` |
| FFmpeg is not in the installer. The app finds it (variable, `tools`, PATH, own install folder) or installs a pinned build (release 9.1 "essentials", checked by SHA-256) when a job needs it. | `engine\src\ffmpeg.rs:20-22`, `:60-77`, `:124` |
| The FFmpeg on the dev machine (a full build) has the AAC encoder and the filters `loudnorm`, `ebur128`, `adelay` and `amix`. Whether the pinned "essentials" build has them: not checked. | `ffmpeg -filters`, `ffmpeg -encoders`, 2026-12-23 |
| The app makes no speech and plays no sound. | Search of `engine\src` for text-to-speech terms, 2026-12-23: no result |
| A request must name a local host; when it names an origin, that must be the app's own. A request that changes something needs the app secret in the `x-distill` header. A request body is limited to 20 MB plus 1 MB, except audio import. | `engine\src\main.rs:418-447`, `:2249` |
| The app page policy is `default-src 'self'` with no separate rule for media. A saved page or deck is shown in a sandbox with no network, sound or video. The app policy text is fixed by a test. | `engine\src\main.rs:480`, `:5399`; `engine\src\security_tests.rs:13` |
| Deleting a piece removes the folder of the job that made it, and the rows and folders of its waiting "add slides" jobs. No other job kind is looked for. | `engine\src\main.rs:1186-1226` |
| A library backup copies every file under the folders it adds, except names that start with `.writing-`, and waits while a job is active. Which folders it adds: not checked. | `engine\src\main.rs:1230-1263`, `:1294-1308` |
| The desktop shell saves every download to the Downloads folder and tells the page. | `src-tauri\src\main.rs:161` |
| Whether `<video>` plays with sound in the app window (WebView2) under the app policy: not checked. | — |
| Analysis time, for scale: "a 27 minute video took about 20 minutes with Codex". | `engine\src\estimate.rs:28` |

## 2. Measurement (2026-12-23, owner's PC)

Machine: Ryzen 9 7950X, AMD integrated graphics (no NVIDIA), Edge 159.0.4402.72. A throwaway test: a small local server serves one page; headless Edge opens it with plain flags and no `--disable-gpu`; the page draws each frame as a function of time, gives it to the browser's own H.264 encoder (WebCodecs), and sends the result back with HTTP POST. Source, raw results and a picture of three frames: evidence folder, `bench-2026-12-23\`.

| Case (1080x1920, 30 fps, 900 frames) | Time in the page | Frames per second |
| --- | --- | --- |
| HTML/CSS page drawn into a canvas (HTML-in-Canvas), hardware encoder | 15.5 s (19.2 s with browser start and stop) | 58 |
| Canvas-only page, hardware encoder, 1 worker | 12.2 s | 73.7 |
| Canvas-only page, hardware encoder, 3 workers | 12.9 s | 70 |
| Canvas-only page, software canvas and software encoder, 6 workers | 7.2 s | 125.1 |
| HTML/CSS page, three browsers at the same time (300 frames each) | 15.3 s for the 900 frames | no gain |

- The HTML/CSS output had 900 frames, H.264 High, 1080x1920 (FFprobe). Frames 12, 100 and 899 showed the right frame number, Vietnamese text with marks, rounded cards, shadows and a gradient (`dom_sheet.png`).
- The owner's screenshot-loop tool measured about 24 frames per second on this PC with another film (`D:\Working\MeVideo Kit\rc-lite\NOTES.md`, read by a sub-agent, not re-run).
- Chrome's documentation says HTML-in-Canvas is stable from Chrome 157 (blog post dated 2026-10-26).
- Not measured: the wide format (1920x1080, the same number of pixels), real Distill scenes, charts, figures, sound, videos longer than 30 s, a busy computer, another computer.

## 3. Goal

A person can ask for a short summary video (about 45 to 90 seconds) with a reading voice, upright or wide, together with a page or a deck, before the job starts. The same can be asked later for a finished piece. Each idea in the video comes from the checked analysis and shows where it is in the source. The picture is made on this computer; only the words to say go to the voice service, after a yes. The AI writes only short texts into ready templates, so a video costs few tokens.

## 4. Rounds

| Round | Content | Status |
| --- | --- | --- |
| R1 Video with voice | The choice on the start page and on a finished piece; upright and wide; voice on or off; the template kit and the Distill video skill; script from the saved analysis; six scene kinds with text and motion; the deck looks; one voice service; sound track with a loudness check; MP4 saved with the piece; player and "Save video" | This spec; approved |
| R2 More sound | Word captions; music and sound effects; a choice of voices; a second voice service; a check of the spoken words | Outline only; needs its own decisions |
| R3 More forms | Chart, figure, number and contrast templates; editing a scene; a slower path for an old browser; video in the phone copy | Outline only |

## 5. Behaviour, round R1

1. **The choice before a job.** The start page has a row "Summary video" (vi: "Video tóm tắt") with three choices: Off, Upright 9:16, Wide 16:9. It shows for a page and for a deck. It starts at Off each time. With Off, the job is the same as today. When a format is chosen, the row also asks "Voice": On or Off. Voice starts at On when a voice service is set up. When none is set up, Voice is Off and the row says where to set one up.
2. **The choice on a finished piece.** A finished page or deck has the action "Make summary video". It opens a small dialog that asks the format, the voice and, when needed, the yes for paid use, with Create and Cancel.
3. **Known before the wait.** When the computer has no Edge or Chrome of version 157 or later, the row and the action are not available and say why ("Update Microsoft Edge to make a video"). The app reads the version of the program file; it does not start the browser for this. When a format is chosen, the estimate line says that a video is included.
4. **Two jobs, one after the other.** With a format chosen at Create, the app makes and saves the page or deck as today. Then it queues one video job for that piece by itself. A video that fails never changes or removes the piece: the piece shows "Video failed", the reason and "Try again". One video job per piece at a time; a second request is refused with a message.
5. **The video job.** It makes no new analysis: it reads the saved records. It shows its steps in Processing ("Writing the script", "Checking", "Reading aloud", "Drawing", "Saving") and can be cancelled. The app window can close while it runs, as for other jobs.
6. **Script.** The AI writes a script from a cut of the saved analysis: 6 to 10 scenes. For each scene it gives only the kind (a template name from the selection map, section 6), the ids of the units it comes from, the short texts for that template's slots, and the words to say. The AI writes no HTML, no CSS, no colour, no position, no time and no motion. The script always holds the words to say, so a voice can be added later with no new script.
7. **Paid use.** The script call uses the text AI connection and the yes rule of today. The yes the person gives at Create also covers the script call and the voice call of the video they chose there (owner: V5; extended to the voice by the lead, M2). When Voice is on, the row names the voice service and says that it can charge. The yes is asked for the voice even when the text AI is a subscription tool. Without the yes, and without the standing setting, no paid call is made.
8. **Grounding check (no AI).** The app rejects a script when:
   - a scene names a unit that does not exist, or a content scene names no unit;
   - a quote is not an exact part of that unit's evidence quote (spaces aside);
   - a number on screen or in the words to say is not in the text of the named unit (or in the main question or conclusion for the opening and closing scenes);
   - a text is longer than its limit in the selection map, a text holds markup, or the script has fewer than 6 or more than 10 scenes.
   After a rejection the AI gets the list of faults and one more attempt. A second rejection fails the video job with a message that names the scene. No video is saved and no voice call is made.
9. **Labels.** A scene from a unit whose status is "inference" or "uncertain" shows that label. A content scene shows "Source mm:ss" (vi: "Nguồn mm:ss"), the start of its first evidence snippet, only when the source has times. The time is written as in the rest of the app: 0:07, 12:34, 1:02:05.
10. **Timing.** The app computes every time. A scene stays long enough to read: letters / 15 + 1.5 seconds, at least 3 seconds (the owner's own rule, `D:\Working\MeVideo Kit\skills\which-way-short\SKILL.md:102`). With Voice on, a scene also lasts at least as long as its clip plus 0.6 seconds. The words to say are at most 30 for a scene and 220 for a script (about 80 seconds at 2.7 words per second). 30 frames per second. (Default, can be changed.)
11. **Last card.** The app writes the last scene itself: the title of the piece and the name of the source. It has no words to say.
12. **Look.** The video uses the deck look tokens. A deck's video uses that deck's look; a page's video uses the default look from Settings. Light version. (Default, can be changed.)
    How a scene is designed (owner, 2026-12-23, after four rounds of remarks and two moving trials; the choice is "Hướng A: ánh sáng"): light and depth. The ground of each scene has many soft tones made from the look's colours, and its lights travel slowly; it is never white and never an empty block of colour. One shaded body in the shape of the look lives through the whole film and takes a new task in each scene: a sun behind the hook, the holder of an idea's number, one part for each step, a horizon under the quote, the ground of the takeaway, a small sign at the source. A second body, far away, fills the low part where the first one is small. The words are very large, come in one after the other and leave before the next scene. No two scenes side by side have the same layout, and something moves during the whole scene. A line at the top shows how far the film is.
13. **Format and drawing.** Upright is 1080x1920; wide is 1920x1080. Both are 30 frames per second, H.264 in an MP4 file. A headless Edge or Chrome opens a page that the app serves. The page draws each frame from the time alone (the same time always gives the same picture), encodes it in the browser, and sends the video to the app. The browser runs with its sandbox on, in a temporary profile, with no extensions, and ends with the app. FFmpeg writes the MP4 file; if FFmpeg is missing, the app installs it as today and says so. There is no other drawing path in R1. (Default, can be changed.)
14. **Receiving the video.** The drawing page gets a key that works once, only for its own job, only while that job is drawing. The key is not the app secret. The route takes data only with that key and only up to a fixed size. After the job, the key is refused.
15. **Checks before saving.** The video job fails with a clear message, and saves nothing, when:
    - a text does not fit its box in any scene (checked in the page before drawing);
    - the file does not have exactly the planned number of frames;
    - a whole scene shows one unchanged picture;
    - no frame arrives for 30 seconds;
    - with Voice on: a clip is silent or much too short for its words, the sound is longer than the picture, or the loudness is outside the target.
16. **Result and reuse.** The script, the voice clips and the video are saved in the piece's folder. A piece keeps at most one video per format. The second format, a new drawing after a failure and a drawing after a look change all use the saved script and the saved clips: no AI call and no voice call. Adding a voice to a silent video makes voice calls only. "Write a new script" is a separate action, asks first, and replaces the script, the clips and the videos. Deleting the piece deletes them.
17. **Watching.** The piece shows "Summary video" with a player in the app and "Save video". When both formats exist, the person switches between them. The player does not start by itself.
18. **Words** in Vietnamese and English, like the rest of the app.
19. **Voice.** Settings has a section "Voice" where the person sets up the voice service with their own key; the key is kept like the other service keys. The first service is the Gemini voice (M1). One fixed voice for each language in R1. With Voice on, the app sends to that service, scene by scene, only the words to say, the language and the voice name. A voice call that was paid for is never repeated by the app by itself. When a clip fails, the job stops with the reason; "Try again" asks only for the missing clips, and "Make without voice" finishes a silent video. When no key exists or the service refuses the key, the job stops before any call.
20. **Sound track.** With Voice on, the file has one sound track (AAC). Each clip starts at the start of its scene. The loudness is -16 LUFS, within 1, and the true peak is at most -1.5 dBTP. With Voice off, the file has no sound track, unless music is chosen (section 14). (Target: default, can be changed; the owner's films with music use -14, `which-way-short\SKILL.md:31`.)

## 6. Selection map (R1)

One machine-readable file holds this map, like the chart map of today. The script prompt, the answer schema, the grounding check, the templates and the defaults all read it. (Owner's rule of 2026-12-09 for features with many forms.)

| Kind (template) | Use when | Avoid when, and use instead | Slots and limits | Comes from |
| --- | --- | --- | --- | --- |
| `hook` | First scene: the question the source answers | The source has no real question: state its sharpest claim | `line` 14 words | `main_question` |
| `idea` | One concept, claim or mechanism from the overview | It needs more than two lines: use `steps`, or two `idea` scenes | `headline` 8 words, `support` 16 words | One unit |
| `steps` | A unit of kind step or mechanism with 2 to 4 ordered parts | More than 4 parts: two scenes. No order: use `idea` | `title` 6 words; 2 to 4 `step`, 7 words each | One or two units |
| `quote` | A unit has a short, strong sentence in its evidence | The sentence is over 22 words: use `idea` | `quote` 22 words, exact | Evidence of one unit |
| `takeaway` | Last content scene: what to remember | — | `line` 16 words | `main_conclusion` |
| `source` | Always last; written by the app | — | none from the AI | Source record |

Every kind except `source` also has the slot `say`: the words to say, at most 30. Order rule: `hook` first, `takeaway` before `source`, at most two `quote` scenes, no two scenes from the same unit. The map also records, for each kind, the motion preset, the reading time rule and the size limits per format.

## 7. Template kit and skills (R1)

Owner's requirement of 2026-12-23: rewrite the video skills for Distill and prepare templates, so that later AI agents fill templates and spend few tokens. The kit has three parts. Each part follows a pattern the repository already has (section 1).

| Part | Path (proposed) | Reader | What it holds |
| --- | --- | --- | --- |
| A. Script skill | `skills\summary-video\SKILL.md` | The app's AI at the script step (compiled in, like the slide skill) | How to choose scenes for a short video, how to write the short texts and the words to say, the grounding rule. It does not describe how a template looks |
| B. Selection map | `engine\src\video_map.json` | The AI (as input), the schema, the check, the templates, future agents | Section 6 as data |
| C. Design skill | `.claude\skills\video-design\` | An agent that adds or changes a template | The template contract, the time-motion rules, the safe areas per format, the recipe "add a template", a gallery page and a check script |

Template contract:

- One template per kind: one HTML fragment with named slots and one CSS block. The same markup draws both formats; the stage says which format it is. Text sizes and safe areas are set per format.
- Colour and type come only from the look tokens, so every template works in every look.
- Motion is a named preset that is a function of time. A template never uses a clock, a CSS animation or a CSS transition. The real-time motion of `slide-design` is not reused; its easing values and stagger numbers are.
- The app fills the slots with escaped text. A slot never takes HTML.
- Each template file exists once in the repository. The app compiles in that file; the gallery and the check script of part C read the same file.
- To add a kind later: one map entry, one template file and one gallery row. No new rule in the script skill is needed when the map entry states its signals.

Token budget (what makes a video cheap):

- The script request carries part A and part B: together at most 8,000 bytes. For scale, the slide step carries 7,615 bytes of guidance today.
- The script request carries a cut of the analysis: the main question, the main conclusion, and at most 16 units (the overview units, then their children), each with title, summary, kind, status and evidence quote. It carries no transcript text and no `explanation`.
- The request carries nothing from part C and no template file.
- The answer for 10 scenes is at most 8,000 characters, the words to say included.
- A second format, a new drawing, a look change and a voice added later cost no AI call (section 5 point 16).

Where the rules come from: the owner's own skills (`which-way-short` for the reading rule and the upright safe areas; `film-check` for the script-against-facts and layout checks; the `machine-anatomy` lessons for the voice) and `slide-design` (tokens, easing). The Reelcrew skills are read for ideas only: no text, code or asset of theirs is copied (their packages carry no licence that allows it; found earlier in this session, not checked again today). The notice for Emil Kowalski's values (MIT) stays where `slide-design` has it.

## 8. Non-goals (R1)

Music (added later, section 14) and sound effects. Word captions. A choice of voices. A voice model that runs on this computer. A check of the spoken words by the speech engine. Chart, figure, number and contrast templates. Pictures or clips from the source video. Editing a scene. A square format. A saved default for the video choice in Settings. A video-only output with no page or deck. A video in the phone copy. A slower path for an old browser. Templates written by the AI at run time. Embedding Electron, Node.js or fframes.

## 9. Decisions

Decided by the owner on 2026-12-23, in the owner's words:

| ID | Decision | Owner's words |
| --- | --- | --- |
| V1 | The voice is in the first round. | "giọng đọc sẵn luôn từ đầu" |
| V2 | Both formats. The person chooses upright or wide before Create. | "cho phép user chọn video ngang hay dọc trước khi bấm create" |
| V3 | The video is a choice that is asked before the job starts. The lead also keeps the action on a finished piece, with the same question, because a retry and older pieces need it. | "biến nó thành một option cần hỏi trước khi bắt đầu chạy" |
| V4 | The video is an addition to a page or deck. | "video đi kèm bài" |
| V5 | The yes for paid AI at Create also covers the video's script call. | "v5ok" |
| Kit | A Distill video skill and ready templates are part of the work. | "viết lại các skill và chuẩn bị các template sẵn phù hợp với app distill để sau này các AI agent có thể tự ráp vào template cho tiết kiệm token" |
| Build | The lead closes the spec and hands the build to an Opus agent, which writes the detailed implementation plan, uses the dev workflow with parallel sub-agents, and works up to the PR. | "bạn chốt spec xong thì giao cho agent opus triển khai làm. agent này có thể sau đó viết implement plan chi tiết và dùng quy trình dev để gọi các sub agent làm song song để speed up và work till PR" |

Decided by the owner on 2026-12-23, first proposed as defaults of the lead. The owner's words, given in the spec-writing session and relayed from there to the build lead the same day: "Xác nhận M1, M2". This is not a yes to any live paid call.

| ID | Decision | Reason |
| --- | --- | --- |
| M1 | The first voice service is the Gemini voice, with the person's own key. | The owner's own films use it; the app already has a Gemini connection for text |
| M2 | The yes at Create also covers the voice call of the video chosen there; the row names the service and says it can charge. | The same rule as V5, on the same screen |

Other defaults of the lead (can be changed): 6 to 10 scenes; the timing and word limits of point 10; the voice is optional for each video and a silent video stays possible; one fixed voice per language; no words on screen that follow the voice; -16 LUFS; light version of the look; the row starts at Off each time; no drawing path for a browser older than 157; at most one video per format per piece; 30 frames per second; a file of at most 40 MB; the three kit parts and their paths (section 7); the token budget numbers.

## 10. Acceptance criteria (R1)

- AC-V01 The start page has the row with Off, Upright and Wide, for a page and for a deck, and it starts at Off. With Off, the job and its recorded AI requests are the same as today. With a format chosen, the piece is published first, then one video job with that format is queued for it. The action on a finished piece asks the format and the voice before it queues the job. A second request while one runs gives the message and queues nothing.
- AC-V02 The video job makes no analysis call: with the fixture provider, one script request and at most one correction are recorded. The saved records of the piece have the same bytes after the job.
- AC-V03 A script with an unknown unit, a quote that is not in the evidence, a number (on screen or to say) that is not in the unit, or a text with markup is rejected. After the second rejection the job fails, the message names the scene, no video file exists and no voice request is recorded.
- AC-V04 The kinds, slots and limits come from the selection map file alone: a test changes one limit in a copy of the file and sees the AI input, the schema and the check follow it.
- AC-V05 For a fixed script and fixed clips the scene times follow point 10, and two runs give the same number of frames.
- AC-V06 Each file is MP4, H.264, 30 frames per second, with exactly the planned frames: 1080x1920 for upright and 1920x1080 for wide. With Voice off it has no sound track. A video is at most 40 MB.
- AC-V07 In both formats, Vietnamese text shows its marks in the look's type. With every text at its limit, no text leaves its box or the safe area. A text that cannot fit fails the job; it is never cut in the video.
- AC-V08 "Source mm:ss" shows the right time for a source with times and is absent for a source without times. A unit with status inference or uncertain shows its label.
- AC-V09 The video of a deck uses that deck's look: in a sampled frame, the ground and the body have the tones that the stage mixes from the look's tokens, and the same scene in two different looks has clearly different tones. (Reworded 2026-12-23: since direction A of section 5 point 12, a ground is a mix of tokens and lights, not one plain token.)
- AC-V10 Cancel stops the browser and leaves no part of a video. A failed drawing runs again with the saved script and clips and records no new AI or voice request.
- AC-V11 A drawing page that stops sending frames fails within the limit. A scene with one unchanged picture fails the job. (Test hooks.)
- AC-V12 With no browser of version 157 or later, the row and the action are not available and say why, and Create with Off works as today. A browser that passes the version check but lacks the feature fails the video job at once with the message and writes no file.
- AC-V13 The video route refuses data without the job key, with the app secret alone, with a used or ended key, and above the size limit. The drawing browser has its sandbox on and a temporary profile, and is gone when the engine stops.
- AC-V14 The piece shows the player and "Save video"; the video plays with its sound and can be moved to another time in the app window; with two formats the person switches between them; the saved file plays in the Windows player (owner check).
- AC-V15 Deleting the piece removes its script, clips and videos. "Write a new script" replaces them only after the confirmation. A library backup holds the videos.
- AC-V16 On the owner's PC a 90 second video, in each format, is drawn and saved in under 2 minutes after the script and the clips are ready. The measured times are recorded. This is a check on this PC, not a promise for other computers.
- AC-V17 Pages, decks, PDF and PNG export and "add slides" work as before. The existing tests pass, apart from the known loopback failures, which are listed apart. The app policy text and the analysis fingerprint are unchanged, so no saved piece is analysed again.
- AC-V18 All new words exist in vi and en; the row, the dialog, the Voice section and the player work with the keyboard.
- AC-V19 A video job that fails leaves the page or deck complete and usable. The piece shows the failure, the reason and "Try again".
- AC-V20 The second format of a piece is made from the saved script and clips: no AI request and no voice request is recorded for it.
- AC-V21 Every kind in the map has one template and every template has a map entry; the build fails if not. Each template file exists once in the repository.
- AC-V22 The gallery shows every template in both formats and in all seven looks, with every text at its limit. In every one, no text leaves its box or the safe area, and the look checker passes. The owner checks the gallery sheets before the drawing task builds on them.
- AC-V23 The script request holds no HTML and no CSS. Parts A and B are together at most 8,000 bytes. The analysis cut holds no transcript text and no `explanation`. A 10 scene answer is at most 8,000 characters. The measured sizes are recorded.
- AC-V24 No template uses a clock, a CSS animation or a CSS transition: the same time gives the same picture, proved by drawing one frame twice and comparing. Owner decision, 2026-12-24: the same to the eye is enough; it need not be the same to the last bit (section 12).
- AC-V25 The design skill has a recipe to add a template. A test follows it with a fixture kind (one map entry, one template file) and gets a drawn scene with no other code change.
- AC-V26 With a format chosen, the row asks Voice On or Off. With no voice service set up, Voice is Off and the row says where to set one up. A video with Voice off records no voice request.
- AC-V27 With the fixture voice service, the sound of each scene starts at the start of that scene, within one frame, and each scene lasts at least its clip plus 0.6 seconds. The file has one AAC track that is not longer than the picture. The measured loudness is -16 LUFS within 1 and the true peak is at most -1.5 dBTP.
- AC-V28 A voice request holds only the words to say, the language and the voice name: a test reads the recorded requests. The key is in no log, no record and no error message.
- AC-V29 Without the yes and without the standing setting, no voice request is made. With a subscription text tool and Voice on, the yes is asked. A failed clip stops the job; "Try again" asks only for the missing clips; "Make without voice" gives a silent video with no further voice request.
- AC-V30 Settings has the Voice section: set, replace and remove the key. Automated tests use a fixture voice service and never read the owner's credential store or call the real service. One live check with the real service runs only with the owner's yes: the owner listens to one Vietnamese and one English video.
- AC-V31 A clip that is silent or much too short for its words fails the job with a message, and no file is saved.
- AC-V32 (added 2026-12-23, asked by the owner for this PR: "để gộp chung với PR sắp tới luôn"; not a part of the video) On every customizable select the list opens below its field when it fits there, and above only when it does not. The list of a start-page chip (Language, Level, AI, Look) starts at the left edge of the chip, 6 px from its border, and is at least as wide as the chip. A browser test in `tests_app/browser/` measures both cases. Source: commit `6e1737d`.
- AC-V33 (added 2026-12-23, owner check) The note line of the summary video keeps its place. Choosing a shape, a voice or Off moves nothing outside the video row, in a window 1000 to 1440 px wide. A browser test measures it.
- AC-V34 (added 2026-12-23, owner check) The start page asks for the source first: source, page or slides, slide look, summary video, defaults and options, then the yes, the create button and the estimate. The create button stays in view while the sheet is in view. The order of the Tab key is the order on the screen. Enter in the link field still creates.
- AC-V35 (added 2026-12-23, owner decision) Settings, Voice offers Gemini and Soniox. Soniox uses the Soniox key that transcription uses. The yes names the service, the job keeps the service that the yes named, and a yes for one service never pays for the other. The rules of AC-V27 to AC-V31 hold for both. A second shape with the same service makes no voice request; after a change of service the clips are made again, with a yes.
- AC-V36 (added 2026-12-23, owner decision: "cho mục Voice nhận khóa tên GEMINI_API_KEY") The Gemini voice also takes a key from the environment variable `GEMINI_API_KEY`. The order: `GEMINI_VOICE_API_KEY`, then the key saved in the app, then `GEMINI_API_KEY`. So a key that a person saves in the app is used before the general one. Settings, Voice says that the key comes from the computer and names the variable; the key itself is never shown. A key that is found is not a yes: AC-V29 and AC-V35 hold. The variable changes nothing for another connection.
- AC-V37 (added 2026-12-24, after the merge of PR 34; follows the owner's decision D3 of `editor-finishing`: a hidden part is not in the page, the exported file or a copy of it at all) A part that a person hid on a page is not in a script, on the picture or in the words of a video that is made afterwards. A saved script that uses a hidden idea counts as out of date: the app says so and asks for a new script, as after added slides. A video that was finished before stays until a person makes a new one. The words that a person changed on the page are the words the video starts from. While a page is edited, the button and the panel of the video are away, as with slides, and they show the state of the saved page again afterwards.

Owner decisions of 2026-12-23 after the first trial: "Chốt cả hai" (the new order of the start page, and Soniox in this PR). A voice that runs on this computer (VieNeu-TTS is the candidate) is a later change of its own; the owner decided how it comes: "khi nào người đọc cần thì tải về giống các package khác" (downloaded when a person needs it, like the other packages, and not in the installer). These are not a yes to any live paid call.

## 11. Tasks (R1)

State on 2026-12-24: all tasks T0 to T16 are done, reviewed and merged. The branch holds master `5ea44ac` with the repairs of old unstable tests (PR 32 and PR 33, merged on 2026-12-24 on the owner's yes). It also holds master `aaf936a` (PR 34 and PR 35: page editor, Ask AI, release copy, library move) and master `c5992d5` (PR 36 and PR 37: early choices on Create, the keyboard focus in the library and in Processing). The owner accepted the screens in the app window on `857aaa6` on 2026-12-24; no video was made in that trial. The owner accepted the scenes (AC-V22). On the owner's PC a video of 89 seconds with sound is made in 40.9 to 49.8 seconds (three runs in each format on `058e060`, with other programs open; 38.4 to 42.7 seconds on `bcaaaf5`; AC-V16). The live check of the voice (AC-V30) ran on 2026-12-24 on `a9cd68e`, in the real window, with page and script by the owner's Codex plan. Gemini refused the first request with 402 or 429 and made no sound, so the owner chose Soniox (`tts-rt-v2`, voice Adrian). One Vietnamese video (60 seconds, 8 clips) and one English video (76 seconds, 9 clips) were made with no refusal and no repeated request. Both play, move to another time and have sound in the window. The owner listened to both and accepted the voice. The check found two faults: T14 and T15. The saved Vietnamese file opens in the owner's Windows player (AC-V14, the owner's word on 2026-12-24). On 2026-12-24 all mandatory checks passed on `685d061` (engine and window 2,294 passed, browser 573 passed and 1 skipped, process checks passed); after it only this record changed. The owner asked for the release on 2026-12-24 ("release sau khi xong"). Results of the live drawing tests, the installer and the release are in the pull request.

| ID | Outcome | AC | Needs | Evidence runs |
| --- | --- | --- | --- | --- |
| T0 | The kit: selection map, script skill, six templates in two formats, time-motion presets, gallery, check script, design skill | V21, V22, V24, V25 | — | Gallery drawn in headless Edge on the dev machine; sheets in the evidence folder; owner check on the sheets |
| T1 | A script for a fixture piece: schema from the map, prompt, analysis cut, grounding check, times | V02 to V05, V08 (data), V23 | The map file of T0 | Rust unit tests, dev machine, fixture provider |
| T2 | A script becomes a checked MP4 in both formats: drawing page, browser start, job key, FFmpeg, guards | V06, V07, V08 (picture), V09, V11 to V13, V16 | T0, T1 | Live Rust tests on the dev machine (need Edge 157+ and FFmpeg), kept apart like the export tests; page tests in Playwright (whether its browser has HTML-in-Canvas: not checked) |
| T3 | The video job on a piece: queue after Create, steps, cancel, run again with no AI, second format, save, delete, backup | V01 (engine), V10, V15, V17, V19, V20 | T1, T2 | Rust API tests with the fixture provider |
| T4 | The row on the start page, the dialog, the Voice section, progress, player, "Save video", words | V01 (screen), V12 (screen), V14, V18, V26 (screen) | T3, T5 | Playwright headless; owner check in the real window |
| T5 | The voice service: connection and key, fixture service, clips for a script, the yes, reuse, failure paths | V26 (engine), V28 to V31 | The script shape of T1 | Rust tests with the fixture voice service; no real call |
| T6 | The sound track: clips placed on the scene times, loudness, sound checks, the final file | V27, V06 (sound), V14 (sound) | T2, T5 | Live Rust tests on the dev machine with FFmpeg and fixture clips; one live check with the owner's yes (AC-V30) |
| T7 | Start page: source first, nothing moves; then the choice of the voice service on the screen | V33, V34, V35 and V36 (screen) | T4; the screen part of V35 needs T8 | Playwright headless; owner check in the real window |
| T8 | Soniox as a second voice service in the engine | V35 and V36 (engine), V27 to V31 | T5 | Rust tests with the fixture voice service; no real call |
| T9 to T10 | The key from `GEMINI_API_KEY` and the choice of the voice service: screen (T9) and engine (T10) | V35, V36 | T7, T8 | As T7 and T8 |
| T11 | A hidden part of a page is not in its video | V37 (engine) | Master with PR 34 | Rust API tests with the fixture provider |
| T12 | The video stands aside while a page is edited; the reader header with the new buttons | V37 (screen) | Master with PR 34 | Playwright headless |
| T13 | A refusal of the voice service names its limit: a short one, the day, no credit, or not allowed | V30, V35 | First live request of 2026-12-24, refused with 402 or 429 | Rust tests with the fixture voice service; Playwright headless |
| T14 | After a refusal by the voice service, the page offers the other service, with a yes of its own | V35 | Live check of 2026-12-24 | Playwright headless |
| T15 | A long heading keeps a clear space above the text below it | V21, V22 | Live check of 2026-12-24 | Kit checks and live drawing tests on the dev machine |
| T16 | When two drawings of one show differ, the live test keeps both films and prints the size of the difference | V24 | T15 | Live drawing tests on the dev machine |

Order that allows parallel work (the build lead decides): fix the map file first; then T0 (templates), T1 and T5 touch different files and can run at the same time; then T2; then T3 and T6; then T4.

Process checks: T2 starts a new kind of child process, so `verify-lifecycle` (`tests_app\verify\`) must pass on the candidate.

## 12. Risks and what is not verified

- HTML-in-Canvas is new (stable since October 2026) and exists only in Chrome and Edge. A later browser version can change it. The app checks before the wait (point 3) and at the drawing; a slower path is in R3.
- The measurement used a made-up scene in the upright format. Real templates, the wide format and the looks' type are not measured.
- On this PC the integrated graphics card is the limit; more browsers do not help. Other computers are not measured.
- The Gemini voice was never heard: the only live request was refused (402 or 429). Its request shape follows the service's documentation; a sound answer from the real service is not checked. The Soniox voice is checked live and accepted by the owner in both languages. The real price of a video is not measured for either service.
- Two drawings of the same show are not always the same to the last bit (AC-V24). Sizes, positions, colours and texts were equal in every trial. Before the encoder, a few pixels differ by 1 or 2 of 255 steps, in about one trial of ten, before and after T15. In the finished film the difference can be larger: in the worst pair that was kept (2026-12-24), 6.6% of the pixels of one picture differ, most by 1 to 3 steps, one by 50; the lowest SSIM of a picture is 0.9996, and side by side the pictures look the same. The cause is not proven (the graphics card and the encoder are suspected). The live test stays strict, so it can fail by chance: it did so twice on 2026-12-24. On a failure it keeps both films and prints the numbers (T16).
- The app cannot check that the voice said the right words in R1. A silent or too-short clip is caught; a wrong word is not.
- Whether the pinned FFmpeg "essentials" build has the AAC encoder and the loudness filter is not checked. If not, the pinned build or the method must change, and that is reported to the owner.
- Script quality is the largest product risk. The grounding check stops wrong quotes and numbers; it does not judge whether the summary is good. The owner check judges that on real pieces.
- Templates make a video cheap and safe, and also less varied: six kinds can look repetitive across many videos. The looks and R3's templates add variety.
- The token budget numbers are targets, not measurements. T1 records the real sizes.
- The version check reads a file; whether that is reliable for every install of Edge and Chrome is not checked.

## 13. Notes for the build (implementation; the builder may change them and reports why)

- The measured page pattern: `<canvas content="drawable">` with a child marked `drawable`; set styles in `requestAnimationFrame`, call `canvas.requestPaint()`, draw in `canvas.onpaint` with `ctx.reset()` and `ctx.drawElementImage(el, 0, 0)`, then `new VideoFrame(canvas)` and `VideoEncoder` (`avc1.640028`, Annex B). Wait on the encoder's `dequeue` event when its queue is long. Flags `--disable-frame-rate-limit --disable-gpu-vsync` raised 43 to 50 frames per second on a short run.
- Try `prefer-hardware` first, then `prefer-software` (both were supported on the test PC).
- The request body limit is 20 MB plus 1 MB (`main.rs:437-447`): send the video in parts, or give the video route its own limit.
- Do not reuse `--disable-gpu` from the export launcher for this path.
- The drawing page is the app's own page, so the reader sandbox policy (`main.rs:5399`) does not fit it; it needs `connect-src 'self'` and scripts from the app.
- Insert AI text as text, never as HTML.
- Deleting a piece looks only for "add slides" jobs (`main.rs:1201-1203`): the video job kind must be added there, or its rows and folder stay behind.
- The backup reads each file whole into memory (`main.rs:1259`); a video of about 40 MB is within reach, a much larger file is not checked.
- Put the script skill in its own folder and keep it out of the digest of `skills.rs:7-9`: a change there would make every saved piece look out of date.
- The start page can offer an existing piece for the same source instead of a new job (`ui\index.html:101`, `existing-result`; its rules were not read). Decide what the video choice does in that case and report it.
- Voice: follow the picture service for the paid rule and the key (`illustration.rs:835`, `:943`; `providers.rs:1066`). Ask for one clip per scene, so the scene times come from the clip lengths and need no word times. Name each saved clip by a hash of its words, voice and language, so reuse is exact.
- Sound: place the clips with FFmpeg (`adelay`, `amix`), then measure and set the loudness (`loudnorm`, two passes); copy the video stream.
- A new Rust crate, a new program in the installer or a change of the pinned FFmpeg build needs the owner's approval (`docs\agent-workflow\project-setup.md`).
- seek2mp4 (Apache-2.0) and fframes (MIT) were studied for technique only; no code of theirs is used.

## 14. Background music (added 2026-12-31)

Asked by the owner: a video without a voice had no sound at all. The owner chose tracks by ear and allowed their licence, which asks for the author to be named.

1. The start row and the dialog have **Background music**: the tracks of the app, one file of the person, or **No music**. **Automatic, to match the content** is chosen at first (point 6). The API takes `music` (a track id, `own` or `auto`); without it there is no music, as before.
2. Tracks: seven by Kevin MacLeod (CC BY 4.0), 67 to 90 seconds each, in `engine/assets/music` with their sources and changes. A track of a licence that needs no author can be added with no credit.
3. A person's file (MP3, M4A, WAV, OGG or FLAC by its first bytes, at most 20 MB) is kept in the app's config folder, not in the library, and takes the place of the one before. The app cannot know its licence.
4. Sound: the file repeats to the end of the video, fades in and out, and the track keeps the loudness of point 20. With a voice the music stands 9 dB under it in the pauses and 20 dB under it while it speaks (`sound.rs`).
5. A track that asks for its author puts "Kevin MacLeod (CC BY 4.0)" on the end card, and the panel shows the full words to paste into the description of the post.
6. Automatic choice (added 2027-01-01, asked by the owner): the text AI that writes the script also names the mood of the subject (`mood`, rules in `skills/summary-video/SKILL.md`), and the app maps it to a track (`music.rs`). A mood with two tracks takes one by the piece, so another video of the same piece keeps it. A script without a mood (written before this) gets the calm track; **Rewrite the script** gives it a mood. The video says which track was picked.

| Mood | Subject | Track |
| --- | --- | --- |
| `serious` | illness, death, accidents, disasters, crime, money loss, legal trouble | Easy Lemon |
| `explain` | how something works, research, technology, history; also when none fits | Wallpaper, Local Forecast |
| `curious` | a puzzle, mystery, investigation or surprising fact | Sneaky Snitch |
| `upbeat` | tips, how-to, daily life, reviews, good news | Carefree |
| `funny` | comedy or playful source | Monkeys Spinning Monkeys, Fluffing a Duck |
