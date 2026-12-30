# Change: the Codex text call offers the model fewer tools (codex-text-lockdown)

Base: master `cc77e51`. The text call's comment said helper agents were off. They were not.

## What changed
`codex_text_args` (`engine/src/providers.rs`) adds `CODEX_TEXT_LOCKDOWN` to the shared flags: `features.view_image`, `unified_exec`, `code_mode`, `multi_agent_v2`, `image_generation`, `plugins`, `apps` set to `false`, and `--no-subagents`. The call that makes a picture is not changed (it needs the image tool).

## Evidence: what the model is offered
Codex 0.180.0, model gpt-6.1-terra. `codex exec` was pointed at a local stand-in model service that recorded the request, with an empty `CODEX_HOME`. No real service was called and no sign-in was sent.

| Flags | Offered to the model |
|---|---|
| before | `exec`, `wait`, `request_user_input_async`, `list_agent_models`, `sleep`, and six `collaboration` tools including `spawn_agent`; inside `exec`: `apply_patch`, three MCP resource tools, `view_image`, clock |
| after | `exec`, `wait`, `request_user_input_async`, `sleep`; inside `exec`: `apply_patch`, three MCP resource tools, clock |

## Real call
On 2026-12-30 one real text call with these flags (Codex, gpt-6.1-terra, a made-up source) returned valid JSON with the right total in 4.5 s. It was made through the app's writing function in a test build, not the packaged app.

## Not verified
- An older Codex that does not know a key or `--no-subagents` is expected to fail the call; not tried.
- The text call does not check the events that the tool reports. This change does not add that check.
- `exec` cannot be switched off for these models.
