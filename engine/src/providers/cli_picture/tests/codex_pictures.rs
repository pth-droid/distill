//! Tests of the picture that Codex makes (part B of change `local-sources-r2`, task B3, repaired by the owner's decision
//! B-D3a = A), with stand-in tools only. No real tool is started and no model is called: each test puts a small Node
//! script in place of Codex for its own thread (`tool_seam`), and a temporary folder in place of the home folder of Codex
//! (`CODEX_HOME`), which the stand-in is given as its own.
//!
//! The decision: Codex may use only its own image tool (its shell is off, its sandbox is read-only); the image tool saves the
//! picture in `$CODEX_HOME\generated_images`, and the app only READS it there. Codex stays closed for READING pictures.
//!
//! What the stand-in does is the assumption that is not verified with a real call: it reports an image-generation item
//! (with the path of the file, or without it) and leaves the file in `generated_images`, below a folder of its own.

use super::*;
use super::illustration::{codex_home, resolve_codex_home};
use crate::illustration::{self, Context, Outcome, Purpose, Request};
use crate::test_pictures::png;

const PROMPT: &str = "FIXED INSTRUCTION\n\nText of the place (data, a JSON string): \"Savings grow.\"\nMake the picture now.";

/// A Codex stand-in that makes the picture: the events of a turn, the file of the picture (`source.png`, next to the script)
/// in `generated_images` of its `CODEX_HOME`, and an image item that names that file (`SAVED`) or does not.
const CODEX_MAKES: &str = r#"
async function main(info) {
  const file = path.join(process.env.CODEX_HOME, 'generated_images', 'thread-1', 'ig_1.png');
  fs.mkdirSync(path.dirname(file), {recursive: true});
  emit({type:'thread.started', thread_id:'thread-1'});
  emit({type:'turn.started'});
  fs.writeFileSync(file, fs.readFileSync(path.join(here, 'source.png')));
  emit({type:'item.completed', item:{id:'i0', type:'image_generation', status:'completed', revised_prompt:'a plant'SAVED}});
  emit({type:'item.completed', item:{id:'i1', type:'agent_message', text:'done'}});
  emit({type:'turn.completed', usage:{input_tokens:900, cached_input_tokens:0, output_tokens:700}});
}
"#;

/// The stand-in that reports the path of the file that it made.
fn makes_and_says_where() -> String {
    CODEX_MAKES.replace("SAVED", ", saved_path:file")
}

/// The stand-in that makes the picture and does not say where.
fn makes_and_says_nothing() -> String {
    CODEX_MAKES.replace("SAVED", "")
}

/// A rig, a home folder of Codex in it that the call uses, and a Codex stand-in with this script and this picture.
struct Setup {
    rig: Rig,
    home: PathBuf,
    provider: Provider,
    _tool: tool_seam::Guard,
    _home: tool_seam::CodexHomeGuard,
}

impl Setup {
    fn new(body: &str, picture: Option<Vec<u8>>) -> Self {
        let rig = Rig::new();
        let home = rig.dir.join("codex-home");
        std::fs::create_dir_all(&home).unwrap();
        if let Some(bytes) = picture {
            std::fs::write(rig.dir.join("source.png"), bytes).unwrap();
        }
        let stand_in = tool_seam::place("codex", node(), vec![rig.script(body).display().to_string()]);
        let placed = tool_seam::place_codex_home(&home);
        let provider = make_provider(&json!({"provider": "codex"}), None).unwrap();
        Self { rig, home, provider, _tool: stand_in, _home: placed }
    }

    fn images(&self) -> PathBuf {
        self.home.join("generated_images")
    }

    /// A picture that was in the folder before the call (another call of Codex, another day). The call starts after it.
    fn an_older_picture(&self, name: &str, bytes: &[u8]) -> PathBuf {
        let folder = self.images().join("older-thread");
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join(name);
        std::fs::write(&path, bytes).unwrap();
        std::thread::sleep(Duration::from_millis(150));
        path
    }

    /// Every file below `generated_images`, with its size: what the folder holds.
    fn tree(&self) -> Vec<(String, u64)> {
        fn walk(folder: &Path, root: &Path, found: &mut Vec<(String, u64)>) {
            for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
                let path = entry.path();
                if path.is_dir() {
                    walk(&path, root, found);
                } else {
                    found.push((path.strip_prefix(root).unwrap().display().to_string().replace('\\', "/"), entry.metadata().unwrap().len()));
                }
            }
        }
        let mut found = Vec::new();
        walk(&self.images(), &self.images(), &mut found);
        found.sort();
        found
    }

    async fn image(&self) -> (Result<ImageReply, ProviderError>, bool) {
        image(&self.provider, &limits()).await
    }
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
async fn codex_makes_a_picture_with_its_image_tool_alone_and_the_app_only_reads_it() {
    let picture = png(300, 300, 5);
    let setup = Setup::new(&makes_and_says_where(), Some(picture.clone()));
    let older = setup.an_older_picture("old.png", &png(256, 256, 1));
    let before = std::fs::read(&older).unwrap();
    let (result, sent) = setup.image().await;
    let reply = result.unwrap();
    assert!(sent);
    assert_eq!(reply.bytes, picture);
    assert_eq!(reply.model, "gpt-6.1-terra");
    assert_eq!(reply.usage["output_tokens"], 700);
    let calls = setup.rig.calls();
    assert_eq!(calls.len(), 1, "one call for one picture");
    let call = &calls[0];
    let args = args_of(call);
    // The lock-down of the text call stays whole; the one thing added is the image tool. No shell, no write sandbox.
    for flag in ["--ignore-user-config", "--ignore-rules", "--ephemeral", "--skip-git-repo-check", "--json", "approval_policy=\"never\"", "forced_login_method=\"chatgpt\"", "web_search=\"disabled\"", "features.multi_agent=false", "features.shell_tool=false"] {
        assert!(args.iter().any(|arg| arg == flag), "{flag}: {args:?}");
    }
    assert!(has(&args, "--sandbox", "read-only"), "{args:?}");
    assert!(!args.iter().any(|arg| arg == "workspace-write" || arg == "danger-full-access" || arg.contains("sandbox_workspace_write")), "{args:?}");
    assert!(!args.iter().any(|arg| arg == "features.shell_tool=true"), "{args:?}");
    assert!(has(&args, "-c", "features.image_generation=true"), "{args:?}");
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
    assert_call_folder_gone(&setup.rig);
    // The app only read: nothing in the image folder was written, moved or deleted, the picture is still there.
    assert_eq!(setup.tree(), [("older-thread/old.png".to_string(), before.len() as u64), ("thread-1/ig_1.png".to_string(), picture.len() as u64)]);
    assert_eq!(std::fs::read(&older).unwrap(), before);
    assert_eq!(std::fs::read(setup.images().join("thread-1").join("ig_1.png")).unwrap(), picture);
}

#[tokio::test]
async fn when_the_stream_gives_no_path_the_one_file_made_after_the_start_is_the_picture() {
    let picture = png(320, 256, 6);
    let setup = Setup::new(&makes_and_says_nothing(), Some(picture.clone()));
    // Two pictures are there from before: they belong to no call of this run and are never taken.
    setup.an_older_picture("a.png", &png(256, 256, 1));
    setup.an_older_picture("b.jpg", &crate::test_pictures::slide_jpeg(320, 256, 2, &[], b""));
    std::fs::write(setup.images().join("older-thread").join("notes.txt"), "not a picture").unwrap();
    let (result, _) = setup.image().await;
    assert_eq!(result.unwrap().bytes, picture);
    assert_eq!(setup.tree().len(), 4, "nothing was added by the app or taken away: {:?}", setup.tree());
}

#[tokio::test]
async fn no_new_file_is_no_picture_and_more_than_one_is_an_error_that_never_guesses() {
    // None: the tool made nothing in its image folder.
    let setup = Setup::new("async function main(info) { emit({type:'thread.started'}); emit({type:'turn.completed', usage:{}}); }", None);
    setup.an_older_picture("old.png", &png(256, 256, 1));
    let (result, sent) = setup.image().await;
    assert_eq!(code_of(&result), "no_picture");
    assert!(sent);
    assert_call_folder_gone(&setup.rig);
    // No image folder at all.
    let setup = Setup::new("async function main(info) { emit({type:'turn.completed', usage:{}}); }", None);
    assert_eq!(code_of(&setup.image().await.0), "no_picture");
    // Two new pictures and no path in the stream: no guess.
    let two = r#"async function main(info) {
      const folder = path.join(process.env.CODEX_HOME, 'generated_images', 't');
      fs.mkdirSync(folder, {recursive: true});
      for (const name of ['one.png', 'two.png']) fs.writeFileSync(path.join(folder, name), fs.readFileSync(path.join(here, 'source.png')));
      emit({type:'item.completed', item:{id:'i', type:'image_generation', status:'completed'}});
      emit({type:'turn.completed', usage:{}});
    }"#;
    let setup = Setup::new(two, Some(png(300, 300, 3)));
    let (result, _) = setup.image().await;
    let error = result.err().expect("an error");
    assert_eq!(error.code, "more_than_one_picture");
    assert!(error.message.contains("more than one picture"), "{}", error.message);
    assert_eq!(setup.tree().len(), 2, "the app took none and deleted none");
    // The stream names two different files: the same, no guess.
    let said_two = r#"async function main(info) {
      const folder = path.join(process.env.CODEX_HOME, 'generated_images', 't');
      fs.mkdirSync(folder, {recursive: true});
      const files = ['one.png', 'two.png'].map(name => path.join(folder, name));
      for (const file of files) fs.writeFileSync(file, fs.readFileSync(path.join(here, 'source.png')));
      for (const file of files) emit({type:'item.completed', item:{id:file, type:'image_generation', saved_path:file}});
      emit({type:'turn.completed', usage:{}});
    }"#;
    let setup = Setup::new(said_two, Some(png(300, 300, 3)));
    assert_eq!(code_of(&setup.image().await.0), "more_than_one_picture");
}

#[tokio::test]
async fn a_path_that_the_stream_gives_is_taken_only_inside_the_image_folder_and_only_for_a_plain_picture_file() {
    let picture = png(300, 300, 7);
    // A path outside `generated_images` is never taken, and a path that climbs out of it by `..` is not inside it. With
    // no new file in the folder, there is no picture.
    for reported in ["path.join(here, 'source.png')", "path.join(process.env.CODEX_HOME, 'generated_images', '..', '..', 'source.png')", "path.join(process.env.CODEX_HOME, 'auth.json')"] {
        let body = format!(
            "async function main(info) {{ fs.mkdirSync(path.join(process.env.CODEX_HOME, 'generated_images', 't'), {{recursive: true}}); fs.writeFileSync(path.join(process.env.CODEX_HOME, 'auth.json'), fs.readFileSync(path.join(here, 'source.png'))); emit({{type:'item.completed', item:{{id:'i', type:'image_generation', saved_path: {reported}}}}}); emit({{type:'turn.completed', usage:{{}}}}); }}"
        );
        let setup = Setup::new(&body, Some(picture.clone()));
        let (result, _) = setup.image().await;
        assert_eq!(code_of(&result), "no_picture", "{reported}");
    }
    // A path inside the folder that names a folder, or a file that is not there, is not a picture: the new file that the call
    // made is looked for instead (and found, when there is one).
    for reported in ["path.dirname(file)", "path.join(path.dirname(file), 'missing.png')", "path.join(path.dirname(file), 'notes.txt')"] {
        let body = CODEX_MAKES.replace(
            "emit({type:'item.completed', item:{id:'i0', type:'image_generation', status:'completed', revised_prompt:'a plant'SAVED}});",
            &format!("fs.writeFileSync(path.join(path.dirname(file), 'notes.txt'), 'words'); emit({{type:'item.completed', item:{{id:'i0', type:'image_generation', saved_path:{reported}}}}});"),
        );
        let setup = Setup::new(&body, Some(picture.clone()));
        let (result, _) = setup.image().await;
        assert_eq!(result.unwrap_or_else(|error| panic!("{reported}: {error}")).bytes, picture, "{reported}");
    }
    // A file that is too large is not read, whoever names it.
    let big = r#"async function main(info) {
      const file = path.join(process.env.CODEX_HOME, 'generated_images', 't', 'big.png');
      fs.mkdirSync(path.dirname(file), {recursive: true});
      fs.writeFileSync(file, Buffer.alloc(11 * 1024 * 1024));
      emit({type:'item.completed', item:{id:'i', type:'image_generation', saved_path:file}});
      emit({type:'turn.completed', usage:{}});
    }"#;
    assert_eq!(code_of(&Setup::new(big, None).image().await.0), "answer_too_large");
    // The kinds of file that are taken are PNG and JPEG by name.
    let odd_name = makes_and_says_nothing().replace("ig_1.png", "ig_1.bin");
    assert_eq!(code_of(&Setup::new(&odd_name, Some(picture.clone())).image().await.0), "no_picture");
    let jpeg = makes_and_says_nothing().replace("ig_1.png", "ig_1.jpeg");
    assert_eq!(Setup::new(&jpeg, Some(picture)).image().await.0.unwrap().bytes.len() > 0, true);
}

#[tokio::test]
async fn a_stream_that_shows_a_command_or_more_than_the_image_tool_is_refused_and_no_picture_is_taken() {
    for (name, event) in [
        ("a command", "{type:'item.completed', item:{id:'a', type:'command_execution', command:'dir', status:'completed', exit_code:0}}"),
        ("a command that has begun", "{type:'item.started', item:{id:'a', type:'command_execution', command:'dir', status:'in_progress'}}"),
        ("a web search", "{type:'item.completed', item:{id:'a', type:'web_search', query:'x'}}"),
        ("an outside tool", "{type:'item.completed', item:{id:'a', type:'mcp_tool_call', server:'s', tool:'t'}}"),
        ("a helper agent", "{type:'item.completed', item:{id:'a', type:'collab_tool_call'}}"),
        ("a file change", "{type:'item.completed', item:{id:'a', type:'file_change', changes:[]}}"),
        ("an item of no kind", "{type:'item.completed', item:{id:'a'}}"),
        ("an event that is not known", "{type:'something.new'}"),
    ] {
        // The picture is made as well: the stream is what is refused, and nothing of the call is used.
        let body = format!(
            "async function main(info) {{ emit({{type:'thread.started'}}); emit({event}); const file = path.join(process.env.CODEX_HOME, 'generated_images', 't', 'ig.png'); fs.mkdirSync(path.dirname(file), {{recursive: true}}); fs.writeFileSync(file, fs.readFileSync(path.join(here, 'source.png'))); emit({{type:'item.completed', item:{{id:'i', type:'image_generation', saved_path:file}}}}); await sleep(300); }}"
        );
        let setup = Setup::new(&body, Some(png(300, 300, 1)));
        let (result, _) = setup.image().await;
        assert_eq!(code_of(&result), "lockdown_failed", "{name}: {:?}", result.as_ref().err());
        assert_call_folder_gone(&setup.rig);
    }
    // A line that is not an event is refused too.
    let setup = Setup::new("async function main(info) { console.log('hello there'); }", None);
    assert_eq!(code_of(&setup.image().await.0), "lockdown_failed");
}

#[tokio::test]
async fn a_spent_limit_a_missing_sign_in_and_a_failed_run_end_the_call_with_the_codes_of_the_text_call() {
    for (name, stderr, code_expected) in [
        ("a spent limit", "usage limit reached", "quota"),
        ("no sign-in", "not logged in, run codex login", "authentication"),
        ("something else", "boom", "provider_failed"),
    ] {
        let body = format!("async function main(info) {{ emit({{type:'thread.started'}}); process.stderr.write({stderr:?}); process.exitCode = 1; }}");
        let setup = Setup::new(&body, None);
        let (result, sent) = setup.image().await;
        assert_eq!(code_of(&result), code_expected, "{name}");
        assert!(sent);
        let error = result.err().unwrap();
        assert!(!format!("{error:?}").contains(stderr), "{name}: no word of the tool in the error");
    }
}

#[tokio::test]
async fn two_calls_of_codex_that_are_asked_for_together_run_one_after_the_other() {
    // Each call takes the picture that was made after it started, so a second call must not run while the first one does.
    let body = r#"async function main(info) {
      fs.appendFileSync(path.join(here, 'order.txt'), 'start\n');
      const file = path.join(process.env.CODEX_HOME, 'generated_images', 't', 'ig_' + process.pid + '.png');
      fs.mkdirSync(path.dirname(file), {recursive: true});
      await sleep(600);
      fs.writeFileSync(file, fs.readFileSync(path.join(here, 'source.png')));
      emit({type:'item.completed', item:{id:'i', type:'image_generation', status:'completed'}});
      fs.appendFileSync(path.join(here, 'order.txt'), 'end\n');
      emit({type:'turn.completed', usage:{}});
    }"#;
    let setup = Setup::new(body, Some(png(300, 300, 2)));
    let (first, second) = tokio::join!(setup.image(), setup.image());
    assert_eq!(code_of(&first.0), "ok");
    assert_eq!(code_of(&second.0), "ok");
    let order = std::fs::read_to_string(setup.rig.dir.join("order.txt")).unwrap();
    assert_eq!(order.lines().collect::<Vec<_>>(), ["start", "end", "start", "end"], "the two calls overlapped: {order}");
}

#[test]
fn the_home_folder_of_codex_is_resolved_as_codex_resolves_it() {
    let home = Some(PathBuf::from("C:\\Users\\someone"));
    // The variable, when it is set and not empty.
    assert_eq!(resolve_codex_home(Some("D:\\somewhere\\codex".into()), home.clone()), Some(PathBuf::from("D:\\somewhere\\codex")));
    // Otherwise `.codex` in the home folder of the person.
    assert_eq!(resolve_codex_home(None, home.clone()), Some(PathBuf::from("C:\\Users\\someone").join(".codex")));
    assert_eq!(resolve_codex_home(Some("".into()), home), Some(PathBuf::from("C:\\Users\\someone").join(".codex")));
    // No variable and no home folder: nowhere to look.
    assert_eq!(resolve_codex_home(None, None), None);
    // A test never looks in the home folder of the person: with no folder placed, there is none.
    assert_eq!(codex_home(), None);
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
        let picture = png(320, 256, 9);
        let setup = Setup::new(&makes_and_says_where(), Some(picture.clone()));
        let piece = setup.rig.dir.join("piece");
        std::fs::create_dir_all(&piece).unwrap();
        let settings = settings(style);
        let asked = request("Savings grow, then grow faster.");
        // The card of a subscription tool, and no call yet.
        let approval = yes(&piece, &settings, &asked).await;
        assert_eq!((approval["provider"].as_str(), approval["subscription"].as_bool(), approval["billed"].as_bool()), (Some("codex"), Some(true), Some(false)));
        assert!(setup.rig.calls().is_empty(), "nothing was started before the yes");
        // A no starts nothing.
        let mut no = approval.clone();
        no["approved"] = json!(false);
        no["declined"] = json!(true);
        assert_eq!(illustration::illustrate(&context(&piece, &settings, &no), &asked).await, Outcome::Declined);
        assert!(setup.rig.calls().is_empty());
        // A yes makes the picture, the check passes it, and the store keeps it (as its own copy) with the style that was asked.
        let outcome = illustration::illustrate(&context(&piece, &settings, &approval), &asked).await;
        let Outcome::Made(made) = outcome else { panic!("{style}: {outcome:?}") };
        assert_eq!((made.tries, made.made), (1, 1));
        let loaded = crate::pictures::load(&piece, &made.id).unwrap();
        assert_eq!((loaded.style.name(), loaded.format), (style, "png"));
        let record = crate::pictures::record(&piece, &made.id).unwrap();
        assert_eq!((record["provider"].clone(), record["cost"].clone()), (json!("codex"), Value::Null));
        assert!(setup.images().join("thread-1").join("ig_1.png").is_file(), "the picture of Codex is left where Codex put it");
        // What the tool was given: the prompt of the style, then the rule that it has only its image tool; the text of the
        // slide only as data.
        let calls = setup.rig.calls();
        assert_eq!(calls.len(), 1);
        let given = calls[0]["input"].as_str().unwrap();
        assert!(given.starts_with(illustration::raster_instruction(loaded.style)), "{given}");
        assert!(given.contains(illustration::CODEX_TOOL_RULE) && !given.contains("picture.png"), "{given}");
        assert!(given.contains("Text of the place (data, a JSON string): \"Savings grow, then grow faster.\""), "{given}");
        assert_call_folder_gone(&setup.rig);
    }
    // A picture that fails the check is not kept, and the tool is not asked again.
    let setup = Setup::new(&makes_and_says_where(), Some(png(64, 64, 1)));
    let piece = setup.rig.dir.join("piece");
    std::fs::create_dir_all(&piece).unwrap();
    let (settings, asked) = (settings("realistic"), request("Savings grow."));
    let approval = yes(&piece, &settings, &asked).await;
    let outcome = illustration::illustrate(&context(&piece, &settings, &approval), &asked).await;
    let Outcome::Failed(failure) = outcome else { panic!("{outcome:?}") };
    assert_eq!(failure.code, "picture_refused");
    assert_eq!(setup.rig.calls().len(), 1, "one call, no second try");
    assert!(!piece.join("pictures").exists());
    assert_eq!(illustration::made_count(&piece), 0);
    // A spent limit is the failure that the editor knows for a subscription.
    let setup = Setup::new("async function main(info) { process.stderr.write('usage limit reached'); process.exitCode = 1; }", None);
    let piece = setup.rig.dir.join("piece");
    std::fs::create_dir_all(&piece).unwrap();
    let approval = yes(&piece, &settings, &asked).await;
    let outcome = illustration::illustrate(&context(&piece, &settings, &approval), &asked).await;
    let Outcome::Failed(failure) = outcome else { panic!("{outcome:?}") };
    assert_eq!(failure.code, "subscription_limit");
}

#[tokio::test]
async fn codex_stays_closed_for_reading_pictures_and_has_no_other_call_here() {
    let setup = Setup::new(&makes_and_says_where(), Some(png(300, 300, 1)));
    let provider = &setup.provider;
    // Reading: closed, as before (`CODEX_PICTURES_REASON` is unchanged).
    assert_eq!(provider.picture_capability(), PictureCapability::No(CODEX_PICTURES_REASON));
    assert_eq!(CODEX_PICTURES_REASON, "not_verified");
    let result = provider.read_picture("INSTRUCTION", &schema(), FRAME, &limits()).await;
    assert_eq!(result.result.err().unwrap().code, "cannot_read_pictures");
    assert!(!result.sent);
    // The drawing call of Claude Code is not a call of Codex.
    let drawing = provider.cli_illustration_call(illustration::SYSTEM_PROMPT, "hello", &illustration::answer_schema(), &limits()).await;
    assert!(drawing.is_err() && drawing.err().unwrap().code == "cannot_make_illustrations");
    assert!(setup.rig.calls().is_empty());
    // A model name that could be read as a flag never goes on the command line of this call.
    let own = make_provider(&json!({"provider": "codex", "codex_model": "--dangerously-bypass-approvals-and-sandbox"}), None).unwrap();
    assert_eq!(own.illustration_capability(), PictureCapability::No("model_not_valid"));
    let (result, sent) = image(&own, &limits()).await;
    assert_eq!(code_of(&result), "configuration");
    assert!(!sent && setup.rig.calls().is_empty());
}
