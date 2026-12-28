# Change: API connections (Gemini, DeepSeek, one output limit)

Status: built (PR 50); not released. Written 2026-12-28.

## Owner decisions (2026-12-28)
- Gemini is used through an API key, not through the sign-in of a Gemini app subscription. Google's terms do not allow third-party software to use the sign-in of its own tools ([Gemini CLI terms](https://github.com/google-gemini/gemini-cli/blob/HEAD/docs/resources/tos-privacy.md)).
- Every Gemini text and picture request asks Google not to store it.
- Suggested Gemini models: `gemini-3.5-flash-lite` for ordinary pieces, `gemini-helium` for important ones. This is advice from the documentation; neither has been tried in the app.
- DeepSeek is not a connection type of its own. It is added as "OpenAI-compatible"; the address field gives examples.
- A saved connection whose address is DeepSeek's asks for low thinking. There is no field for the thinking level.
- One output limit for every API connection.

## How it works
- Gemini: `generateContent` with `store: false`. A picture reply can hold draft pictures marked `thought`; they are passed over.
- Output limit: a text request of an API connection asks for at most 32,768 tokens (Gemini, OpenAI-compatible, Anthropic; the built-in DeepSeek entry already asked for this). When the service answers 400, 413 or 422, the request is sent once more with 8,192.
- DeepSeek: at `api.deepseek.com` a saved connection sends `thinking: enabled` and `reasoning_effort: low`. DeepSeek offers none, low, high and max, and runs "medium" as high.
- Not changed: the built-in DeepSeek entry still has thinking off; reading a picture still allows 4,096 tokens, with thinking off for `deepseek-flash`; the planned output that decides how a source is split (`model_profiles.rs`).

## Output limits looked up (2026-12-28)
| Model | Most the model can write in one answer | Who sets the limit in the app |
|---|---|---|
| Gemini 3.5 Flash-Lite, Gemini Helium | 65,536 | the app (32,768) |
| Claude Haiku 4.5 | 64,000 | the app for an API connection |
| Claude 5 family (Haiku 5.5, Sonnet, Opus) | 128,000 | the app for an API connection; Claude Code with a subscription |
| GPT-6.1 Terra | 128,000 | the app for an API connection; Codex with a subscription |
| DeepSeek V4.1 Flash, V4 Pro | 384,000 | the app |

32,768 is below all of these, keeps one request inside the app's 10-minute wait, and bounds what a run that goes wrong can cost. The app sets no limit for the Codex and Claude Code tools.

## Why there is an output limit at all
- It is a fuse for one request: a model that runs on cannot write, and bill, without end. It is not a limit on a whole job, which makes several requests.
- It helps a request end inside the app's 10-minute wait. A request that is cut off by the wait gives nothing, and the service may still bill it. The limit does not guarantee this: a slow model can take longer.
- The Anthropic API requires the number. Other services use their own default when it is missing, which differs from service to service.

What follows when an answer reaches the limit: while the source is read, the app splits that part and asks again; in the later stages it cannot, and the job stops with an error. A model's own limit does the same, so this is not a reason to set ours.

The earlier limit of 8,192 had no reason recorded in the repository.

## Why thinking was off for DeepSeek
`EVALUATION.md`: on 2026-10-05 a real run at 32,768 tokens used all of them for thinking and left no room for the answer. That was an earlier DeepSeek model and its default (high) level.

## Not verified
- No request to the real Gemini, DeepSeek, OpenAI or Anthropic API was made for this change.
- Whether low thinking leaves enough room for the answer, and whether it gives a better summary than no thinking.

## Also decided or shipped before
- Version 0.5.0 holds joining several files into one page (PR 48, `join-files.md`) and the reading shortcuts on subtitle, video, audio, joined and older pages (PR 49, `back-and-forth-reading.md`).

## Open, not decided
- PowerPoint export with `dom-to-pptx`.
- The fixes from the design critique.
- The slide improvements.
