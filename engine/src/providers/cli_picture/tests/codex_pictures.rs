//! Tests of the picture that Codex makes (part B of change `local-sources-r2`, task B3), with stand-in tools only. No real
//! tool is started and no model is called: each test puts a small Node script in place of Codex for its own thread
//! (`tool_seam`). The decision of the owner (B-D3 = A): Codex may use only its own image tool and write a file in a new
//! empty folder, made for the call and removed after it; nothing else. Codex stays closed for READING pictures.
//!
//! What the stand-in does is the picture of the assumption that is not verified with a real call: it reports an image-generation
//! item and a command, and leaves `picture.png` in the folder it works in.

use super::*;
use crate::illustration::{self, Context, Outcome, Purpose, Request};
use crate::test_pictures::png;

const PROMPT: &str = "FIXED INSTRUCTION\n\nText of the place (data, a JSON string): \"Savings grow.\"\nMake the picture now.";

/// A Codex stand-in that makes the picture: the events of a turn with an image item and a command, and the file of the
/// picture (`source.png`, next to the script) copied to `picture.png` in the folder it works in.
const CODEX_MAKES: &str = r#"
async function main(info) {
  emit({type:'thread.started', thread_id:'t'});
  emit({type:'turn.started'});
  emit({type:'item.completed', item:{id:'i0', type:'image_generation', status:'completed'}});
  emit({type:'item.completed', item:{id:'i1', type:'command_execution', command:'copy picture', status:'completed', exit_code:0}});
  fs.copyFileSync(path.join(here, 'source.png'), path.join(process.cwd(), 'picture.png'));
  emit({type:'item.completed', item:{id:'i2', type:'agent_message', text:'done'}});
  emit({type:'turn.completed', usage:{input_tokens:900, cached_input_tokens:0, output_tokens:700}});
}
"#;

fn codex_with(rig: &Rig, body: &str, picture: Option<Vec<u8>>) -> (Provider, tool_seam::Guard) {
    if let Some(bytes) = picture {
        std::fs::write(rig.dir.join("source.png"), bytes).unwrap();
    }
    let stand_in = tool_seam::place("codex", node(), vec![rig.script(body).display().to_string()]);
    (make_provider(&json!({"provider": "codex"}), None).unwrap(), stand_in)
}

async fn image(provider: &Provider, limits: &PictureLimits) -> (Result<ImageReply, ProviderError>, bool) {
    let sent = AtomicBool::new(false);
    let result = provider.image_call(PROMPT, limits, &sent).await;
    (result, sent.load(Ordering::SeqCst))
}

/// The code of an error, or "ok".
fn code_of<T>(result: &Result<T, ProviderError>) -> String {
    match result {
        Ok(_) => "ok".into(),
        Err(error) => error.code.clone(),
    }
}

fn args_of(call: &Value) -> Vec<String> {
    call["args"].as_array().unwrap().iter().map(|arg| arg.as_str().unwrap().to_string()).collect()
}

fn has(args: &[String], first: &str, second: &str) -> bool {
    args.windows(2).any(|pair| pair[0] == first && pair[1] == second)
}

#[tokio::test]
async fn codex_makes_a_picture_with_its_image_tool_in_a_new_empty_folder_and_nothing_else_is_opened() {
    let rig = Rig::new();
    let picture = png(300, 300, 5);
    let (provider, _tool) = codex_with(&rig, CODEX_MAKES, Some(picture.clone()));
    let (result, sent) = image(&provider, &limits()).await;
    let reply = result.unwrap();
    assert!(sent);
    assert_eq!(reply.bytes, picture);
    assert_eq!(reply.model, "gpt-6.1-terra");
    assert_eq!(reply.usage["output_tokens"], 700);
    let calls = rig.calls();
    assert_eq!(calls.len(), 1, "one call for one picture");
    let call = &calls[0];
    let args = args_of(call);
    // The lock-down of the text call stays, but for the two things that the owner allowed: the sandbox may write (in the
    // folder of the call only) and the tool has a shell, which it needs to leave the picture in that folder.
    for flag in ["--ignore-user-config", "--ignore-rules", "--ephemeral", "--skip-git-repo-check", "--json", "approval_policy=\"never\"", "forced_login_method=\"chatgpt\"", "web_search=\"disabled\"", "features.multi_agent=false"] {
        assert!(args.iter().any(|arg| arg == flag), "{flag}: {args:?}");
    }
    assert!(has(&args, "--sandbox", "workspace-write"), "{args:?}");
    assert!(!args.iter().any(|arg| arg == "read-only" || arg == "danger-full-access"), "{args:?}");
    assert!(has(&args, "-c", "features.image_generation=true") && has(&args, "-c", "features.shell_tool=true"), "{args:?}");
    assert!(!args.iter().any(|arg| arg == "--output-schema"), "the answer is a picture, not a schema");
    assert!(has(&args, "--model", "gpt-6.1-terra") && has(&args, "-c", "model_reasoning_effort=\"low\""), "{args:?}");
    assert!(!args.iter().any(|arg| arg == "--dangerously-bypass-approvals-and-sandbox" || arg == "--full-auto"));
    // The prompt comes on standard input, not on the command line; the last argument says so.
    assert_eq!(args.last().map(String::as_str), Some("-"));
    assert_eq!(call["input"], PROMPT);
    assert!(!args.iter().any(|arg| arg.contains("Savings grow")));
    // The folder it worked in was new and empty, it is the folder that `--cd` named, and it is gone after the call.
    assert_eq!(call["cwdEntries"], json!([]));
    assert_eq!(call["cd"]["path"], call["cwd"]);
    assert_call_folder_gone(&rig);
}

#[tokio::test]
async fn a_stream_that_shows_more_than_the_image_tool_and_a_command_is_refused_and_stopped() {
    for (name, event) in [
        ("a web search", "{type:'item.completed', item:{id:'a', type:'web_search', query:'x'}}"),
        ("an outside tool", "{type:'item.completed', item:{id:'a', type:'mcp_tool_call', server:'s', tool:'t'}}"),
        ("a helper agent", "{type:'item.completed', item:{id:'a', type:'collab_tool_call'}}"),
        ("a file change", "{type:'item.completed', item:{id:'a', type:'file_change', changes:[]}}"),
        ("an item of no kind", "{type:'item.completed', item:{id:'a'}}"),
        ("an event that is not known", "{type:'something.new'}"),
    ] {
        let rig = Rig::new();
        let body = format!(
            "async function main(info) {{ emit({{type:'thread.started'}}); emit({event}); fs.copyFileSync(path.join(here, 'source.png'), path.join(process.cwd(), 'picture.png')); mark('finished.txt'); }}"
        );
        let (provider, _tool) = codex_with(&rig, &body, Some(png(300, 300, 1)));
        let (result, _) = image(&provider, &limits()).await;
        assert_eq!(code_of(&result), "lockdown_failed", "{name}");
        assert_call_folder_gone(&rig);
    }
    // A line that is not an event is refused too.
    let rig = Rig::new();
    let (provider, _tool) = codex_with(&rig, "async function main(info) { console.log('hello there'); }", None);
    assert_eq!(code_of(&image(&provider, &limits()).await.0), "lockdown_failed");
}

#[tokio::test]
async fn a_call_that_leaves_no_picture_or_one_that_is_not_a_plain_file_gives_nothing() {
    // Nothing was saved.
    let rig = Rig::new();
    let (provider, _tool) = codex_with(&rig, "async function main(info) { emit({type:'thread.started'}); emit({type:'turn.completed', usage:{}}); }", None);
    let (result, sent) = image(&provider, &limits()).await;
    assert_eq!(code_of(&result), "no_picture");
    assert!(sent);
    assert_call_folder_gone(&rig);
    // `picture.png` is a folder, not a file.
    let rig = Rig::new();
    let (provider, _tool) = codex_with(&rig, "async function main(info) { fs.mkdirSync(path.join(process.cwd(), 'picture.png')); emit({type:'turn.completed', usage:{}}); }", None);
    assert_eq!(code_of(&image(&provider, &limits()).await.0), "no_picture");
    // Only the files that are named are looked at: a picture with another name is not taken.
    let rig = Rig::new();
    let (provider, _tool) = codex_with(&rig, "async function main(info) { fs.copyFileSync(path.join(here, 'source.png'), path.join(process.cwd(), 'other.png')); emit({type:'turn.completed', usage:{}}); }", Some(png(300, 300, 1)));
    assert_eq!(code_of(&image(&provider, &limits()).await.0), "no_picture");
    // A file that is larger than a picture may be is not read.
    let rig = Rig::new();
    let big = "async function main(info) { fs.writeFileSync(path.join(process.cwd(), 'picture.png'), Buffer.alloc(11 * 1024 * 1024)); emit({type:'turn.completed', usage:{}}); }";
    let (provider, _tool) = codex_with(&rig, big, None);
    assert_eq!(code_of(&image(&provider, &limits()).await.0), "answer_too_large");
}

#[tokio::test]
async fn a_spent_limit_a_missing_sign_in_and_a_failed_run_end_the_call_with_the_codes_of_the_text_call() {
    for (name, stderr, code_expected) in [
        ("a spent limit", "usage limit reached", "quota"),
        ("no sign-in", "not logged in, run codex login", "authentication"),
        ("something else", "boom", "provider_failed"),
    ] {
        let rig = Rig::new();
        let body = format!("async function main(info) {{ emit({{type:'thread.started'}}); process.stderr.write({stderr:?}); process.exitCode = 1; }}");
        let (provider, _tool) = codex_with(&rig, &body, None);
        let (result, sent) = image(&provider, &limits()).await;
        assert_eq!(code_of(&result), code_expected, "{name}");
        assert!(sent);
        let error = result.err().unwrap();
        assert!(!format!("{error:?}").contains(stderr), "{name}: no word of the tool in the error");
    }
}

// ---- Through the gate ----

fn request(text: &str) -> Request {
    Request { purpose: Purpose::Slide, text: text.into(), colours: illustration::look_colours(crate::look_assets(), None, "forest").unwrap(), instruction: None }
}

fn settings(style: &str) -> Map<String, Value> {
    json!({"illustration_provider": "codex", "illustration_style": style}).as_object().cloned().unwrap()
}

fn context<'a>(piece: &'a Path, settings: &'a Map<String, Value>, approval: &'a Value) -> Context<'a> {
    Context { piece_dir: piece, piece_id: "job-1", settings, approval, session_tick: None, cancelled: None }
}

async fn yes(piece: &Path, settings: &Map<String, Value>, asked: &Request) -> Value {
    let none = Value::Null;
    let Outcome::Ask(mut card) = illustration::illustrate(&context(piece, settings, &none), asked).await else { panic!("the gate asks first") };
    card["approved"] = json!(true);
    card
}

#[tokio::test]
async fn a_make_with_codex_asks_first_makes_one_picture_in_either_style_and_keeps_nothing_when_it_fails() {
    for style in ["illustration", "realistic"] {
        let rig = Rig::new();
        let picture = png(320, 256, 9);
        let (_provider, _tool) = codex_with(&rig, CODEX_MAKES, Some(picture.clone()));
        let piece = rig.dir.join("piece");
        std::fs::create_dir_all(&piece).unwrap();
        let settings = settings(style);
        let asked = request("Savings grow, then grow faster.");
        // The card of a subscription tool, and no call yet.
        let approval = yes(&piece, &settings, &asked).await;
        assert_eq!((approval["provider"].as_str(), approval["subscription"].as_bool(), approval["billed"].as_bool()), (Some("codex"), Some(true), Some(false)));
        assert!(rig.calls().is_empty(), "nothing was started before the yes");
        // A no starts nothing.
        let mut no = approval.clone();
        no["approved"] = json!(false);
        no["declined"] = json!(true);
        assert_eq!(illustration::illustrate(&context(&piece, &settings, &no), &asked).await, Outcome::Declined);
        assert!(rig.calls().is_empty());
        // A yes makes the picture, the check passes it, and the store keeps it with the style that was asked.
        let outcome = illustration::illustrate(&context(&piece, &settings, &approval), &asked).await;
        let Outcome::Made(made) = outcome else { panic!("{style}: {outcome:?}") };
        assert_eq!((made.tries, made.made), (1, 1));
        let loaded = crate::pictures::load(&piece, &made.id).unwrap();
        assert_eq!((loaded.style.name(), loaded.format), (style, "png"));
        let record = crate::pictures::record(&piece, &made.id).unwrap();
        assert_eq!((record["provider"].clone(), record["cost"].clone()), (json!("codex"), Value::Null));
        // What the tool was given: the prompt of the style, then the rule to leave the picture in the folder; the text of
        // the slide only as data.
        let calls = rig.calls();
        assert_eq!(calls.len(), 1);
        let given = calls[0]["input"].as_str().unwrap();
        assert!(given.starts_with(illustration::raster_instruction(loaded.style)), "{given}");
        assert!(given.contains("picture.png") && given.contains("Text of the place (data, a JSON string): \"Savings grow, then grow faster.\""), "{given}");
        assert_call_folder_gone(&rig);
    }
    // A picture that fails the check is not kept, and the tool is not asked again.
    let rig = Rig::new();
    let (_provider, _tool) = codex_with(&rig, CODEX_MAKES, Some(png(64, 64, 1)));
    let piece = rig.dir.join("piece");
    std::fs::create_dir_all(&piece).unwrap();
    let (settings, asked) = (settings("realistic"), request("Savings grow."));
    let approval = yes(&piece, &settings, &asked).await;
    let outcome = illustration::illustrate(&context(&piece, &settings, &approval), &asked).await;
    let Outcome::Failed(failure) = outcome else { panic!("{outcome:?}") };
    assert_eq!(failure.code, "picture_refused");
    assert_eq!(rig.calls().len(), 1, "one call, no second try");
    assert!(!piece.join("pictures").exists());
    assert_eq!(illustration::made_count(&piece), 0);
    // A spent limit is the failure that the editor knows for a subscription.
    let rig = Rig::new();
    let (_provider, _tool) = codex_with(&rig, "async function main(info) { process.stderr.write('usage limit reached'); process.exitCode = 1; }", None);
    let piece = rig.dir.join("piece");
    std::fs::create_dir_all(&piece).unwrap();
    let approval = yes(&piece, &settings, &asked).await;
    let outcome = illustration::illustrate(&context(&piece, &settings, &approval), &asked).await;
    let Outcome::Failed(failure) = outcome else { panic!("{outcome:?}") };
    assert_eq!(failure.code, "subscription_limit");
}

#[tokio::test]
async fn codex_stays_closed_for_reading_pictures_and_has_no_other_call_here() {
    let rig = Rig::new();
    let (provider, _tool) = codex_with(&rig, CODEX_MAKES, Some(png(300, 300, 1)));
    // Reading: closed, as before (`CODEX_PICTURES_REASON` is unchanged).
    assert_eq!(provider.picture_capability(), PictureCapability::No(CODEX_PICTURES_REASON));
    assert_eq!(CODEX_PICTURES_REASON, "not_verified");
    let result = provider.read_picture("INSTRUCTION", &schema(), FRAME, &limits()).await;
    assert_eq!(result.result.err().unwrap().code, "cannot_read_pictures");
    assert!(!result.sent);
    // The drawing call of Claude Code is not a call of Codex.
    let drawing = provider.cli_illustration_call(illustration::SYSTEM_PROMPT, "hello", &illustration::answer_schema(), &limits()).await;
    assert_eq!(code_of(&drawing), "cannot_make_illustrations");
    assert!(rig.calls().is_empty());
    // A model name that could be read as a flag never goes on the command line of this call.
    let own = make_provider(&json!({"provider": "codex", "codex_model": "--dangerously-bypass-approvals-and-sandbox"}), None).unwrap();
    assert_eq!(own.illustration_capability(), PictureCapability::No("model_not_valid"));
    let (result, sent) = image(&own, &limits()).await;
    assert_eq!(code_of(&result), "configuration");
    assert!(!sent && rig.calls().is_empty());
}
