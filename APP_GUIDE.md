# Use Distill

## Open the app

Install Distill with `Distill-Setup-<release>-<build>.exe`, then open **Distill** from the Start menu. To see which copy you have, open **Settings → Library and tools → This copy of Distill**: it shows the release number, the build and the build day. The app opens in its own window. Leave the window open while pages are being made. Closing the window stops processing; saved work resumes after the next launch. An interrupted job may need up to 90 seconds to become available again.

The app needs no Python. It finds your library and settings in the same places as before, so pages made by the earlier Python version open as they are. Back up the library (see below) before you first open an older library.

The app needs your signed-in Codex CLI to create new pages with your subscription. In a terminal, use `codex login` if the CLI asks you to sign in. The app uses the Codex sign-in available in the environment where you start it. A subscription allowance can pause processing. Check the job message and retry later when your allowance returns.

## Make your first page

1. The app opens **What do you want to make?** Choose **Interactive page** or **Lecture slides**. The saved default carries a **Default** tag. For slides, also choose a **Slide look**.
2. Under **Source**, keep **YouTube link** and paste a video link, or choose **Transcript file** or **Audio file**.
3. Select **Create interactive page** (or **Create lecture slides**), or press Enter in the link field. The app uses your saved settings. The Processing view shows progress.
4. Open the saved page from your Library.

Your language, knowledge level, and AI provider appear below the link. Select **Edit defaults** to change these settings; **Save preferences** appears at the bottom of Settings once a default changes. To change one of them for this page only, pick it from those small lists. Open **Options for this page** to add a learning goal or name the caption language. Select **Use saved defaults** to reset those choices. API providers still need approval unless you enabled API use in Settings.

Select an idea to see its meaning, conditions, relationships, and original evidence. Open **Dig deeper** for saved child ideas. Use the source timestamp to open the video at that point. Plain text has no verified timestamps. AI claims can still be wrong; original passages and visible uncertainty help you inspect them.

If the source already has a saved page, open it or create a new version. A new version can use another language, goal, level, model, or provider. It keeps earlier versions.

## Interactive page or lecture slides

At the top of the start view, choose what to create: **Interactive page** or **Lecture slides**. Set the usual choice in **Settings → Defaults → Make**.

Lecture slides teach the same checked analysis as a talk you present to a group. The deck opens with a short version that can stand alone: the title, the central question, a slide that answers it, and three or four key ideas with their strongest evidence. The slide **The details** follows, which lists the parts; its presenter notes say that a short talk can stop there. Then come one part per chapter, a slide with the three things to remember, and a final slide with limits and the source. A deck with fewer than eight slides on its chapters has no short version: it has learning objectives before the question and ends with a summary, as every deck made by an earlier version does. It has no quiz. Long review notes are not on the slides: the caveats of the main conclusion and the list of limitations are in the presenter notes of the summary and the final slide, all of them. The summary slide says in one line that its conclusion has caveats, and the final slide says that there are points to keep in mind, without their number. Each content slide lists the times it comes from; a quote slide shows the speaker's original words. Inferences, added background and uncertain points keep their label. The lecture stage makes three or more extra AI requests after the analysis, one of them for the short version; it never re-reads the transcript.

The AI chooses each slide's structure: points, steps, a timeline, a comparison, parallel columns, a table, a pyramid, a funnel, stated figures or a quote. A figure is shown only when the cited ideas state it. The app then draws the slide with a layout from the slide-design library that fits the content: columns, cards, accent panels, timelines, arrows, pyramids, funnels, big numbers, tables and more, each in four variants. It rotates them so two neighbouring slides never share a frame. Re-rendering a deck keeps the same layouts.

Present with a click, the mouse wheel or trackpad, the arrow keys, Page Up/Down (a presenter remote) or the space bar. Each advance first reveals the slide's next point, then moves to the next slide; going back hides the last point, and an earlier slide comes back complete. **Shift** with an arrow skips the remaining points. **B** or **.** blanks the screen; any key brings the slide back. Press **N** for presenter notes, **F** for full screen (again, or Esc, to leave it), or open **Slides** to jump. Full screen works in the app and in an exported file. Choose the deck's look under the format cards, in **Slide look**. Each card is a small slide in that look with what it suits:

- **Forest green** suits teaching and explainers.
- **Maroon and beige** follows the Lighthouse brand: ruby and maroon red on antique cream, set in Bricolage Grotesque. It suits hospitality, history and ceremonies.
- **Navy and ivory** suits business reviews and pitches.
- **High contrast** suits bright rooms and weak projectors.
- **Editorial** suits essays, books and culture.
- **Slate and petrol** suits engineering, data and code.
- **Workshop violet** suits workshops and trainings.

Every look has a light and a dark version, its own title type, and figures drawn in its colours. Bricolage Grotesque travels inside each maroon deck, so the deck looks the same on a phone or a computer without the font. Decks always show their look as it is designed now, so a refined look also reaches decks made earlier. **Settings → Slide looks** sets the starting choice. For a video that already has slides, making them in another look reuses the saved analysis and slide plan, so it needs no AI requests. Light or dark mode stays a choice while you present. **Print / PDF** prints one 16:9 slide per page. On a phone the slides read as a scrolling list.

### Customize a look

Open **Settings → Slide looks** and select **Customize** on a look. The editor lists the look's colours in light and in dark: the slide, its text, the accent, statement slides and the five chart series, with the warning, inference and focus colours folded below. Pick a colour or type its hex code. Titles and body text can take the type of another look. All are installed fonts, so nothing downloads.

The preview shows the look on four sample slides, or on one of your saved decks, and changes as you edit. **Readable on a projector** checks every text pair a deck draws against the slide-design library's contrast targets, in words as well as colour: **Good**, **Close up only** (it may fade on a projector in a lit room) or **Too faint**. ↺ puts one colour back; **Reset to original** puts the whole look back.

**Save look** keeps only what differs from the look as designed. Every deck in that look shows the change when you present or export it, including decks made before the change, and nothing is made again. Leaving the editor with unsaved changes asks first.

When a YouTube video already has an interactive page, choosing lecture slides offers **Make lecture slides from it**. The saved analysis is reused when the language, level, goal, provider and model match, so only the lecture stage runs. The same applies in the other direction. **Create a new version** in a format the source already has always analyses again. **Export HTML** saves a deck as one offline file, like a page.

### Edit slide text

Open the slides and select **Edit slides**. The deck stays as it is, at the slide in view. Every text you can change has a dashed outline. That covers the lecture title, objectives, slide titles, bullets, column headings, timeline and stats entries, part titles, takeaways and presenter notes, which show below each slide. Click a text to select its block, click it again and type. Enter ends a one-line text, and Esc puts a text back. While you type, arrows, space and clicks stay in the text instead of moving the deck. The bar above the slides counts the changes not saved yet. It also names the slide of a text that is empty or longer than its place holds; such text cannot be saved.

**Save changes** writes the text into the deck's saved slides and draws the deck again, with no AI requests. Export and any later look change use the edited text. A slide may move to a layout that fits its new text, but renaming the deck keeps every slide's layout. The source's own words stay as they are: the central question, the conclusion, quotations and the limits slide. A figure on a stats slide must still be a number the source states. **Cancel**, or leaving the deck, asks before dropping unsaved changes. Making the slides again from the source starts from the AI's text, not the edited one.

### Edit the slides themselves

In **Edit slides**, a rail of thumbnails runs down the left, one for every slide, with each part's title slide heading its group. The bar above the slides works on the slide in view:

- **Move up** and **Move down** move it earlier or later, and across a part's edge into the next or the previous part. You can also drag a thumbnail in the rail: drop it on the upper or lower half of another slide, or on a part's title slide to make it that part's first slide. Only your own content slides move; the title, objectives, agenda, part, summary and limits slides are made from the deck. The key ideas of the short version are your own slides too: edit, move, add or hide them as any other.
- **Hide** leaves the slide out when you present, print and export. It stays in the editor, dimmed and tagged **Hidden**; the button then reads **Show**. Hiding a slide never changes the layout of any other slide.
- **Duplicate** copies the slide just after itself. **Add slide** adds a blank bullet slide after it (after a part's title slide, at the start of the part). The new slide teaches the same ideas as its neighbour, so it stays tied to the source; click its text to write it.
- **Delete** removes the slide.
- **Layout…** shows every layout (bullet points, steps, compare two, columns, table, timeline, pyramid, funnel, key figures, quote) with what each one does. Choose one to preview your slide in it. A layout the slide cannot take says why: a pyramid needs three items, key figures must be numbers the source states, a quote needs the source's original words. When a change would cut or merge text, such as a fourth point that a two-column slide cannot hold, a warning lists it before you apply. Points and entries convert by their `Label: text` form where they have one; otherwise the app numbers them or adds placeholder headings for you to edit.
- **Undo** and **Redo** step back and forward through up to 20 saved edits, including text saves. The bar counts the steps. Making the slides again from the source starts a new history.

Each of these is saved at once, with no AI requests, and the editor opens again at the slide you changed. Text you have typed but not saved goes into the same step. Every rule that applies to the AI's slides still applies: a part keeps one to six slides, every slide keeps the ideas it teaches, and a figure on a key-figures slide must be a number the source states, so an edit that would break one is refused with the reason and changes nothing. Adding, deleting, duplicating or moving slides moves the rotation of layouts along with it, so the slides after the change may take different frames; hiding and showing do not. Two slides can end up with the same frame side by side when a hidden slide sits between them.

### Arrange the blocks of a slide

In **Edit slides**, click a title, a point, a column, a row, a picture or a figure to select it. A small toolbar appears on it. Click a text again to change it. Esc, or a click on the empty slide, clears the selection.

- **Change the order.** Drag a point, a step, a column, a row, an objective or a takeaway along its list. The others make room, and a dashed box shows where it will land. Alt+Up and Alt+Down do the same. On a slide with arrows or a timeline the arrows and lines are drawn again for the new order.
- **Move a block.** Drag a title, a picture or a quotation to another place on the slide. A figure, and a whole list, move by the six dots on the toolbar; for a list, first select the whole list with the corner brackets. The block snaps into line with the margins, the middle of the slide and the other blocks, and a thin line shows with what. Hold Alt to place it freely, or Shift to keep it on one line. The arrow keys move it one small step. Steps joined by arrows always move together.
- A block cannot cover other text or leave the slide's safe area. The app refuses such a drop, says why, and puts the block back.
- **Reset position** on the toolbar puts one block back. **Reset positions** in the bar above the slides puts every block of the slide back. A new layout does this too, and tells you.
- **Add a block.** The round **+** at the end of a list adds a point, a step, a column, a row, an objective or a takeaway with placeholder text to type over. A full list has no **+**. A key-figures slide made from the source has none either, because each of its figures must be a number the source states.

Each of these is one edit that **Undo** takes back. The new order shows in every copy of the deck. Moved positions show in the deck, the HTML file, the PDF and the pictures. The app checks a position when you drop the block, so look at the slide again after you make its text much longer or change its look.

### Ask AI to write a text again

In **Edit slides**, select a block and choose **Ask AI** on its toolbar. For all the texts of a slide, choose **Ask AI** in the bar above the slides. On an interactive page, click a text in **Edit page** and choose **Ask AI** above it.

1. Choose **Shorter**, **Simpler**, **More formal** or **Fix the wording**, or type what to change.
2. Wait, or choose **Stop**. The text cannot be changed while the AI works.
3. Read the new text in its place. **Before** and **After** switch between the two.
4. Choose **Apply**, **Try again** or **Discard**. Nothing is saved before you choose **Apply**. **Undo** then takes the new text back in one step. Changes you had not saved yet are saved with it, as a step of their own.

What the AI can change, and what it cannot:

- It changes words only. The number of blocks, their order and the layout stay. Quotes, the transcript, times, the figures of a key-figures slide, pictures and presenter notes never change.
- It gets the selected text and the source's own words about that slide or idea. The app refuses an answer with a number or a name that is in neither, also when you asked for it. Type such a number yourself.
- This check cannot find every mistake. It does not see a wrong statement without a new number or name, a source number in the wrong place, a small number written as a word, a new name that is only the first word of a sentence, or a name without a capital letter. Read the new text before you apply it.

A text from the AI shows the mark **AI edit** in edit mode until you type in it or choose **Accept**. The mark is never in the presented slides, the page or an export.

The provider that made the piece does the work, in the same queue as your other jobs. One request can take up to three tries. If that provider may charge, the app asks for your approval each time, unless you approved API use in Settings. If the piece changed after you asked, nothing is saved and the app says so.

### Export slides as PDF or pictures

When you present a deck, **Export** opens a dialog:

- **PDF** has one 16:9 page for every slide (the same size as **Print / PDF**), just the slide in view, or the short version: the slides from the title to the last key idea, and the final slide with limits and the source, for a deck that opens with one. The pictures offer the same choice.
- **PNG pictures** draws one picture for each slide, 1280 × 720 pixels, or 2× (2560 × 1440) or 3× (3840 × 2160). Several pictures arrive together as one ZIP, numbered in deck order.
- **HTML** is the offline file that presents.

PDF and pictures use the light colours, for paper and projectors, unless you choose **Dark**. They show every point of every slide, with no controls or motion, and leave out hidden slides. They are drawn on this computer with Microsoft Edge or Google Chrome, which Distill finds in their usual folders; set the `DISTILL_BROWSER` environment variable to the program's path to use another Chromium browser. Nothing is uploaded. Drawing takes a few seconds for the whole deck and about a second a picture, three at a time. If no browser is found, the dialog says so.

PDF, pictures and **Print / PDF** have no presenter notes. The summary and final slides there say that there are caveats and limitations, but do not list them and do not point at notes. To give someone the text of those notes, give the HTML file.

A deck saved by an earlier version of the app keeps its saved slides, with the notes on the slide, until it is drawn again, for example by **Save changes** or another slide look.

### Make a release copy

A release copy is a file that you give to other people. **Export** has the switch **Release copy**, for a deck (PDF, PNG pictures and HTML) and for a page (HTML). It leaves out two things:

- On a deck, the mark **Added by the presenter** at the foot of the slides you added.
- The review notes. On a deck these are the lines "Source review: ..." and the line that the text of a slide "was read from the original frame by software", both in the presenter notes. On a page they are the notes "Source review: ...", the label "Overview needs source review" and, under an original frame, the line that the text "was read from this picture by software".

Two texts have other words. In a comparison, an idea without a condition reads "No condition stated". On the slide with the limits, the sentence about added slides reads "Some slides were added by the presenter and were not checked against the source."

These stay, because they tell the reader how far to trust the piece: the slide with the limits, the reasons why the overview is uncertain (on a deck, these and the limitations are in the presenter notes, so the HTML file has them and the PDF and pictures do not), the status badges such as **Uncertain**, **Source scope and limitations**, every other note, and the label **AI-made illustration**.

The app draws the release copy from the saved piece. The piece in your library does not change. The name of the file ends in `-release`. The dialog remembers your last choice for each piece and always shows it before the download.

Before the download the dialog tells you two things. You can go on in both cases:

- The piece is not marked as reviewed (see below).
- A blank slide still has a text that you did not fill in. The dialog gives the number of the slide and the text.

### Mark a piece as reviewed

When you have checked a piece, choose **Mark as reviewed** above it, or the check button on its card in the Library. The card and the reader then show **Reviewed** and the date. Choose it again to take the state back.

The state ends when the content changes: a saved edit, Undo, Redo, a slide or a block added or removed, a moved or hidden part, or a text from the AI that you apply. Another look does not end it. **Accept** on a text from the AI does not end it, because no text changes.

## Figures for processes and machines

When a source explains mechanisms or procedures, such as roasting or brewing coffee, the app can add up to four figures. They appear after the learning views on a page, and after the matching part in lecture slides:

- **Process**: the phases on one time scrubber, with quantity curves, how the subject changes (a coffee bean or a ground particle) and which compounds form or disappear. Drag the scrubber, select a phase, or select **Play**.
- **Apparatus**: a cutaway of a drum roaster, an espresso machine or a pour-over, with heat, air, water, gas, pressure and material flows. Turn each kind of flow on or off, pause the motion, or select a numbered part.
- **Control chart**: two quantities with named regions, such as extraction yield against strength.
- **What if**: raise or lower a setting and follow the effects the source states. It shows direction only, not size.
- **Scale ladder**: the same process from the machine down to molecules.

Every number shows where it comes from. Values the source states appear as dots, and the dashes between them only join them. Reference values that the source does not state carry a label. An illustrative shape hides its numbers. **Figure data** opens the same content as tables. The figure step makes one extra AI request, and only for sources with at least two mechanism or procedure ideas; switching between a page and slides reuses it.

In a process figure, select **Compare a roast log** and choose an Artisan `.alog` file, an Artisan CSV export, or a CSV with a time column. The file is read in your browser only; nothing is uploaded or saved. The app draws your bean and air temperatures next to the source's curve. It also computes the rate of rise from the bean temperature over 30 seconds, and marks dry end, first crack and drop.

## Captions and the spoken language

The app uses the captions in the language the video is spoken in. Subtitles in other languages are often translations, and an auto-dubbed video lists captions for every dubbed audio track, so they are not used unless you choose that language under **Options for this page → Source caption language**. When a video has captions in several languages, the app asks yt-dlp for the spoken language first. If no captions in that language exist, the page says the captions may be a translation.

The same choice is given to the speech engine when the audio is transcribed on this computer. If the local speech model does not support that language, the job stops and says so. Add the source again with another language or with the field empty, or choose a cloud service in Settings first.

If YouTube blocks the caption request, the app tries a second, free route through yt-dlp before it suggests paid transcription. The source then notes that its captions came through yt-dlp.

## When captions are not available

The app asks before it downloads audio or sends audio to a transcription service. Choose either route:

- Import a TXT, SRT, VTT, or transcript JSON file. The text is used as it is, with no cloud request. SRT, VTT, and timed JSON keep source times; VTT `<v Name>` tags and JSON `speaker` fields keep speaker names.
- Add a Soniox key in **Settings → Services API Key** and approve paid transcription for this source. Soniox is the default service.

You can also import an audio file, such as a meeting or lecture recording. Choose **Meeting** or **Lecture or talk** under the file. **Settings → Transcription** sets a service for each kind of recording: meeting recordings, lectures and talks, and YouTube videos without captions. All three start on Soniox. For example, keep Soniox for meetings, where speaker labels matter, and use Groq's free tier for single-voice lectures. The approval card shows which kind of recording it is and which service will receive it. The local copy waits for approval before cloud processing. Audio import accepts files up to 1 GB and sources up to six hours. Audio preparation needs FFmpeg and FFprobe. If the computer does not have them, Distill downloads them once (about 119 MB, checked against a fixed hash) into its own folder, at the start of the first audio job; **Settings → Library and tools → FFmpeg** shows the state and has an **Install FFmpeg** button. A copy on PATH or in the app folder is used first. YouTube audio download uses yt-dlp, which solves YouTube's JavaScript challenge with Deno, or with Node.js when Deno is missing. YouTube changes often: when captions or audio stop downloading, open **Settings → YouTube downloader**, select **Check for update**, then **Update yt-dlp**. The update downloads the newest yt-dlp release from GitHub and replaces only this app's copy. A failed download names the cause, such as a bot check, an age restriction or an outdated yt-dlp, and **Diagnostic details** keep yt-dlp's last lines. YouTube may still block a download. Transcript import remains the recovery route.

Soniox separates speakers. Each passage of a meeting gets a label such as **Speaker 1** or **Speaker 2**, and the reader and the analysis keep it. The labels are numbered by first voice; Soniox does not know names. A recording with one voice, such as a lecture, gets no label. The app uploads the whole recording once, as 16 kHz mono FLAC, so a person keeps one label for the entire recording. Soniox accepts up to five hours per file and bills by audio duration (USD 0.10 per hour on its published price list in October 2026). After success the app deletes the uploaded audio and transcript from Soniox; Soniox removes anything left after 30 days. If processing stops, the saved Soniox request resumes on retry without a second upload.

To use Groq Whisper instead, choose it for that kind of recording under **Settings → Transcription**, after you add its key under **Settings → Services API Key** (a service without its key cannot be chosen). Groq has a free allowance but returns no speaker labels. Groq's free allowance can require a wait for long recordings. The app saves each completed audio section. It cannot inspect or impose your Groq billing plan. Check the plan in your Groq account before approval. A paid account needs the explicit paid route and approval. Source audio is removed after successful transcription by default. After failure or cancellation, temporary audio becomes eligible for cleanup 24 hours later while the worker is running. Select **Delete temporary audio** for earlier removal, or enable **Keep source audio** before creating the job.

To transcribe on this computer, choose **Local** for that kind of recording, then pick the model under **Model on this computer**. It is free, and the audio is not uploaded anywhere. Approving the source is enough; there is no billing question. The app runs the model on the processor with its bundled transcribe-cli. There are two models:

- **Cohere Transcribe 2.0** (Q8_0, about 2.4 GB, Apache-2.0) is the one used unless you choose otherwise. It is for English, Vietnamese and 12 more languages (French, German, Italian, Spanish, Portuguese, Greek, Dutch, Polish, Chinese, Japanese, Korean, Arabic). Only English and Vietnamese have been measured here.
- **Qwen3-ASR 1.7B** (Q8_0, about 2.2 GB) is for other languages.

A model downloads only when a transcription needs it, or when you ask under **Settings → Library and tools**. The same place removes a model; the next transcription that needs it downloads it again. Each sits in its own folder under `%LOCALAPPDATA%\VisualLearningConfig\models`. An earlier Qwen Q4_K_M file (`Qwen3-ASR-1.7B-Q4_K_M.gguf`, in the `qwen3-asr-1.7b` folder) is no longer used: the app never deletes it, and you may delete it yourself. A transcription job that was saved with the earlier model is not reused; start a new generation for it. The job shows how much of the audio is done, and **Cancel** stops it. Local transcription returns no speaker labels. It finds the spoken language by itself and ignores the caption language field, because a forced language made English words in a lecture come out translated into Vietnamese. On a fast computer an hour of audio takes about 10 minutes with Cohere and about 25 minutes with Qwen3-ASR; a slower computer takes longer.

## Providers and charges

Codex is the default. It uses your existing subscription through the local CLI. It does not use an OpenAI API key.

Claude is the second subscription option. It uses the locally installed Claude Code CLI with your Claude subscription sign-in (run `claude`, then `/login`, once). The app removes `ANTHROPIC_API_KEY`, auth tokens, custom endpoints and cloud routing from its environment, so a Claude call is never billed to an API account; a `claude setup-token` subscription token is kept. Each call runs without tools, MCP servers, skills, user settings or saved sessions, and the CLI validates the answer against the stage's JSON schema. It counts against your plan's usage limits; when a limit is reached, the job pauses with a usage message. Leave the model empty to use `sonnet`, type a model name in the Claude Code model field of Settings, or type `CLI default` to use the tool's own default model. An empty Codex model field uses `gpt-6.1-terra` in the same way.

**Model and reasoning level.** Each feature chooses its own. **Settings → Defaults → Analysis model and effort** has, for each subscription, the model and the reasoning effort (Low by default, Medium or High) used to analyse a source. Picture reading (under Defaults) and **Illustration Image** have a model and an effort of their own; an empty model means the model of the analysis, and a higher effort on a picture is slower and can run out of time. To draw with Gemini, add a Google Gemini connection under **Services API Key** (the Gemini key of the voice is a separate one), choose it in **Illustration Image**, and pick a picture model: Nano Banana 2.1 (recommended), Nano Banana 2 Lite or Nano Banana Pro. **Effort** sets how long the model thinks before it draws: Low, Medium (default) or High with Nano Banana 2.1, Low (default) or High with the Lite model, and no choice with Pro; a higher level is slower and can cost a little more. Google charges for each picture and has no free tier for these models. **Settings → Services API Key** holds only sign-ins, connections and keys. Choose **Other model…** to type a name that the list does not offer; `CLI default` uses the tool's own default. A higher level is slower and uses more of your subscription limit. It applies to lessons and slides; reading and drawing pictures stay at Low. Press **Save preferences** afterwards; new work uses the change.

**Picture reading.** At the end of **Settings → Defaults**, choose a provider to let the app look at the pictures of a video (slides, tables, charts and figures on screen) and read PDF pages that have no readable text. It is off by default. Once you choose a provider, pictures go to it without a question; only a PDF with more than 100 pages to read asks first. Each picture is one call to that service; the effort setting does not apply to it. Claude and Codex subscriptions are both offered once their command-line tool is found; each call counts against the usage limits of that subscription. A real picture reading with Codex has not been checked yet. Codex cannot be switched to "no tools": the app switches off what it can, runs it in a read-only sandbox and drops the answer when Codex reports a tool it used.

To use your own provider, open **Settings → Services API Key → Add connection**. Enter a connection name, endpoint, exact model ID, and API format. Add a key if needed. You can save several models from the same provider. Open a saved connection to edit it or select **Use as default**. Read [PROVIDER_CONNECTIONS.md](PROVIDER_CONNECTIONS.md) for connection options.

Approve API use for each page, or enable the API default in Settings. Provider failures do not switch to other providers automatically. Existing DeepSeek access remains available when configured. Saved keys stay in the operating system credential store. Saving a connection sends no AI request.

Keys use the operating-system credential store. They do not appear in saved pages or backups. Environment variables `DEEPSEEK_API_KEY`, `SONIOX_API_KEY`, and `GROQ_API_KEY` are also supported. Removing a saved key does not remove a key supplied by an environment variable.

Open **Generation details** on a completed job to see reported token usage. These records describe the latest processing run; earlier work reused from checkpoints may be missing. Subscription allowance and billed cost are shown as unknown or unavailable because the app cannot read those account details.

## Read a saved piece

- **One layout.** Every reading page lists its sections or chapters at the left and follows the reading there. The notes come first, the drawings (**Other views**) after them. A page made from a video or a recording shows the time of each chapter. In a narrow window the list is a bar at the top. A page made before has this layout too. The screen for editing a page keeps its one column.
- **Back, Forward and reload** work between the screens of the app. A reload opens the same page or slides again. Slides open at the slide you were on, in the same window.
- **Search** (at the foot of a page) looks through the questions, answers and ideas of the page, and through the original text. You can type Vietnamese words without accents. Select a result to go to it. **Search results** or **Back** takes you to the list again.
- A page with a question and a short answer keeps its long conclusion closed. Select **Read the full conclusion** to open it. The notes and limits stay in view.
- In a low window (small, or zoomed), the text gets the screen. **More** holds the actions of the piece and the light or dark switch.

The exported HTML file does not have these four changes: they belong to the app.

### Read without distraction

These changes are in the app and in the exported HTML file.

- **Notes and quotes** wait at the side of each text. Point at the text to see where it stands in the original and the button **Show quote**. At the top of the right column, under **Notes and quotes**, select **Always shown** to keep them in view. In a narrow window this choice is under the reading level. The source support of the overview and the source limitations stand closed at the end of the page.
- **Show quote** puts the quotes in the right column, in the place of the notes. The text does not move. The notes come back when you select the cross, press Escape or read on past the text. In a narrow window the quotes open under the text.
- **Read the original of this section**, beside the title of a section, opens its whole original text in the same column. **See it in its section** under a quote does so too, and marks the passage. A page made from a video or a recording says **Read the transcript of this chapter**, and a time in its notes opens the transcript at that place.
- The **words of the original** have their own colour and letter. All other text was written by Distill.
- A claim of the study itself has no label. A claim from another study, from the authors' reading or added by Distill keeps its label.

## Edit an interactive page

Open a saved page and select **Edit page**. The page stays at the place you were reading.

**Change text.** Every text you can change has a dashed outline: the page title, the main question, the main conclusion, a view's title, an idea's title, summary and explanation, a note, and the limitations. Select an idea to change its texts; **All ideas** lists the ideas that no view shows. Quotes, the transcript and times are the source's own and cannot be changed. An empty or too long text cannot be saved. A new page title also changes the page's name in the library, and its exported file. The source keeps its own title: type that title again, or use **Undo**, to go back to it.

**Ask AI.** The toolbar over a text has **Ask AI**, which writes that text again. See [Ask AI to write a text again](#ask-ai-to-write-a-text-again).

**Hide a part.** Use the eye button on a view, a figure, an idea, a quote, a note, the text from the screen, or the original transcript. In edit mode the part stays in view, dimmed, with the tag **Hidden**, and **Show** brings it back. After **Save changes** a hidden part is not in the page or the exported file at all:

- Hiding an idea also leaves out its connections, its place in every view, the figures that use it, and its text from the screen. Its details that are still visible move up.
- Hiding a quote or a note hides every copy of it. The words of a hidden quote are replaced by `[…]` in the transcript.
- Hiding the transcript keeps only the passages that a visible quote cites.
- At least one idea and one view must stay visible.

Hiding does not search the texts you can still see. If another idea or the conclusion says the same thing in its own words, change that text too.

**Undo** and **Redo** step through the last 20 saved edits. **Cancel**, or leaving the page, asks before dropping unsaved changes. If the page changed in another window, nothing is saved and the app says so. Files you exported before an edit do not change. Your library and its backups keep the hidden parts, so that you can show them again. Lecture slides made from the page start from the AI's analysis: they do not use your text changes, and they can contain parts you hid.

## Save, export, and back up

Select **Export HTML**, then **Download**, to save one interactive file. The dialog also offers a [release copy](#make-a-release-copy). For lecture slides, **Export** also saves a PDF or PNG pictures (see above). It works in a local browser without the app or an internet connection. Opening the original video still needs internet. Select **Print / PDF** in the reader to use your browser's print dialog.

Your default Windows library is stored at `%LOCALAPPDATA%\VisualLearning`. It contains one SQLite database, saved interactive HTML pages, source transcripts, evidence and analysis records, processing jobs, and your preferences. SQLite needs no database server. The Settings view shows the exact location. Keep the database and files together.

To change the saved folder, open **Settings → Library and tools**. Paste a full folder path, for example `D:\MyLearningLibrary`, then select **Change library folder**. Choose a new or empty folder. Finish or cancel running, queued, and quota-waiting jobs first. The app copies the complete library, checks the copied database, and uses the selected folder immediately. The original folder stays as a backup, including a consistent `library-before-move-*.sqlite3` snapshot and `LIBRARY_MOVED.txt` restore instructions. API keys stay in the credential store.

Your folder choice is remembered outside the library in `%LOCALAPPDATA%\VisualLearningConfig\library-location.json`. The app uses it after restart. A `DISTILL_DATA_DIR` environment variable takes priority; an old copied library redirects to its new location. Keep the original backup until you have opened the saved pages in the new location. If a removable drive is unavailable, reconnect it before starting. Do not use a system folder, credential folder, or a folder inside the current library.

In Settings, select **Download library backup** after processing has finished or has been cancelled. The ZIP contains the library database, source files, pages, jobs, preferences and slide looks. It excludes API keys. A large audio library can make the backup take time; avoid other library changes until the download finishes.

To restore, close the app. Copy the ZIP's `library.sqlite3` and `jobs` folder into an empty library folder. Start Distill with that folder by setting the variable `DISTILL_DATA_DIR` for that start, for example in PowerShell: `$env:DISTILL_DATA_DIR = 'D:\MyLearningLibrary'; & "$env:LOCALAPPDATA\Programs\Distill\Distill.exe"`. Save provider keys again if you moved to another computer. Keep your original backup until you have opened the restored pages.

## Recovery

Processing saves completed source and analysis stages. A stopped job offers **Retry saved work** or **Import a replacement transcript**. Changing the AI provider keeps the original source and starts compatible analysis again. Changing a YouTube caption language clears earlier source work and audio approval. To change an imported source's transcription language, import a new source.

Quota waits resume at the reported time. Temporary connection failures have two automatic retries. An interrupted cloud response can already have used quota or paid usage, so that case requires manual retry. Cancellation stops subsequent work when the active request returns or the local process can be stopped.

For a failed job, expand **Diagnostic details** when available. DeepSeek limit errors show the provider, model, analysis stage, source window, request size, output limit, and returned token counts. Validation failures show the failed field and rule. The log does not contain API keys, transcript text, or raw model responses. Earlier failed calls cannot gain missing provider usage data after the fact.

The app picks a free local port each time it starts, so another program on a port cannot block it. If the window says the engine did not start, close Distill completely and open it again.

## What comes later

This version stores interactive learning pages. Digging deeper opens saved explanations. Live AI questions, owner login, hosted processing, cross-device sync, and general article or paper input remain later stages of the master plan. The web, worker, source, provider, and renderer are separate modules to support those stages. Local SQLite files are not a cloud sync service.

## Developer verification

Run the engine tests with `cargo test` and `cargo test --features test-fixtures` in `engine`, and the shell tests with `cargo test` in `src-tauri`.

For browser checks, run `npm.cmd install`, `npx.cmd playwright install chromium`, then `npx.cmd playwright test`. The test server (`tests_app\browser-server.js`) builds the engine with the `test-fixtures` feature, writes an isolated temporary library from `tests_app\fixtures`, and uses authored fixture answers instead of an AI provider. The tests send no AI requests and no audio to cloud services.

An engine built with the `test-fixtures` feature refuses to start (message on stderr, exit code 2, nothing opened or created) unless `DISTILL_TEST_FIXTURES` is `1` and `DISTILL_DATA_DIR` and `DISTILL_CONFIG_DIR` both name existing folders, so a test build can never fall back to your real library or use your saved keys. The browser test server and `verify-lifecycle` set the switch and make those two folders in a temporary folder; do the same when you start a test build by hand. A release build has no such check.

The process checks are in `tests_app\verify`. Build them with `cargo build --release --offline` there. `verify-lifecycle.exe --shell <distill.exe> --engine <distill-engine.exe built with test-fixtures> --mode all` checks that closing the window, killing the app or stopping the engine leaves no process behind and keeps the library intact. `verify-child-stdin.exe --engine <release distill-engine.exe>` checks that tools started by the engine do not wait on its input.

Read [BUILD_STATUS.md](BUILD_STATUS.md) for measured results and remaining limits. Read [MASTER_PLAN.md](MASTER_PLAN.md) for the product design.
