//! The whole way of a drawing with the Edge or Chrome and the FFmpeg of this computer, and a small stage of its own in
//! place of the templates. Each picture of that stage holds its number as black and white squares, so that a test can
//! read from the finished file which pictures it has. Start these tests from PowerShell.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use super::page::KitFile;
use super::*;

/// 12 squares of 60 pixels at the top: the number of the picture. A square in the accent colour, a line of text, and a
/// block that moves. `window.MODE` is how a test makes the page fail.
const STAGE: &str = r#"
window.VideoStage = (() => {
  let show, root, squares, block, line, pixel, faults = [], dots = [];
  const mode = window.MODE, seen = new Set(mode.split(' '));
  if (seen.has('lacks')) delete CanvasRenderingContext2D.prototype.drawElementImage;
  if (seen.has('no-encoder')) delete window.VideoEncoder;
  if (seen.has('hardware-fails')) {
    const Real = window.VideoEncoder;
    window.VideoEncoder = class {
      static async isConfigSupported() { return { supported: true }; }
      constructor(init) { this.init = init; this.real = new Real(init); }
      addEventListener(...given) { this.real.addEventListener(...given); }
      configure(config) { this.bad = config.hardwareAcceleration === 'prefer-hardware'; if (!this.bad) this.real.configure(config); }
      encode(...given) { if (this.bad) setTimeout(() => this.init.error(new Error('bad')), 0); else this.real.encode(...given); }
      get encodeQueueSize() { return this.bad ? 99 : this.real.encodeQueueSize; }
      flush() { return this.real.flush(); }
      close() { this.real.close(); }
    };
  }
  const box = (css) => { const e = document.createElement('div'); e.style.cssText = 'position:absolute;' + css; root.append(e); return e; };
  return {
    async build(given, at) {
      show = given; root = at;
      document.documentElement.dataset.look = show.look;
      for (const [name, value] of Object.entries(show.colours)) document.documentElement.style.setProperty(name, value);
      root.style.cssText = `position:relative;overflow:hidden;width:${show.width}px;height:${show.height}px;background:var(--surface);color:var(--ink);font:60px Segoe UI`;
      squares = Array.from({ length: 12 }, (_, i) => box(`left:${i * 60}px;top:0;width:60px;height:60px`));
      box('left:100px;top:200px;width:300px;height:300px;background:var(--accent)');
      line = box('left:100px;top:600px;width:800px');
      pixel = box('left:1000px;top:900px;width:1px;height:1px;background:#fff');
      block = box('left:0;top:800px;width:200px;height:200px;border-radius:40px;background:var(--feature);box-shadow:0 20px 50px #0006');
      // Far more work than a scene of the app: large see-through circles and hundreds of small squares that never rest.
      if (seen.has('busy')) for (let i = 0; i < 640; i++) {
        const size = i < 40 ? 120 + (i % 7) * 44 : 14 + (i % 5) * 8;
        dots.push(box(`left:0;top:0;width:${size}px;height:${size}px;border-radius:${i < 40 ? 50 : 10}%;opacity:${i < 40 ? .2 : .8};background:hsl(${i * 47} 70% 50%)`));
      }
      if (seen.has('misfit')) faults.push({ scene: 's03', slot: 'line', reason: 'outside_box' });
      if (seen.has('policy')) {
        const script = document.createElement('script');
        script.textContent = 'window.RAN = 1';
        document.body.append(script);
        const out = await fetch('http://127.0.0.1:9/x', { mode: 'no-cors' }).then(() => 'open', (error) => error.name);
        let evaluated = 0;
        try { evaluated = eval('1'); } catch { /* the policy holds */ }
        const blocked = await new Promise((resolve) => {
          document.addEventListener('securitypolicyviolation', (event) => { if (event.effectiveDirective === 'connect-src') resolve(event.effectiveDirective); });
          fetch('http://127.0.0.1:9/y').catch(() => {});
          setTimeout(() => resolve('none'), 2000);
        });
        if (window.RAN || evaluated || out === 'open' || blocked !== 'connect-src') faults.push({ scene: 's01', slot: null, reason: 'policy' });
        if (show.scenes[0].texts.line !== '</script><script>window.RAN=2</script><!-- Tiếng Việt') faults.push({ scene: 's02', slot: null, reason: 'text' });
      }
    },
    seek(frame) {
      const index = show.scenes.findLastIndex((scene) => scene.start <= frame), scene = show.scenes[index];
      const still = seen.has('still') && index === 1, faint = seen.has('faint') && index === 1;
      if (seen.has('stalls') && frame === 45) {
        const canvas = document.getElementById('picture');
        canvas.onpaint = null; // The page lives on and its timers run, but no picture comes any more.
      }
      if (seen.has('dies') && frame === 45) throw new Error('C:\\secret path');
      if (seen.has('slow')) { const until = performance.now() + 700; while (performance.now() < until); }
      const shown = still || faint ? scene.start : frame;
      squares.forEach((square, i) => { square.style.background = (shown >> i) & 1 ? '#fff' : '#000'; });
      line.textContent = scene.texts.line;
      dots.forEach((dot, i) => {
        const a = shown * (.02 + (i % 17) * .004) + i;
        dot.style.transform = `translate(${show.width * (.5 + .48 * Math.cos(a))}px,${300 + (show.height - 300) * (.5 + .48 * Math.sin(a * 1.3))}px)`;
      });
      block.style.transform = `translateX(${(shown * 7) % (show.width - 200)}px)`;
      // One pixel changes by one shade, in the last picture of the scene only.
      pixel.style.background = faint && frame === scene.start + scene.frames - 1 ? '#fefefe' : '#fff';
    },
    problems: () => faults,
  };
})();
"#;

/// The stage in a mode, with the real colours of the looks.
fn kit(mode: &str) -> Kit {
    let mode: &'static str = Box::leak(format!("window.MODE = {};", json!(mode)).into_boxed_str());
    let script = "text/javascript; charset=utf-8";
    Kit {
        templates: vec![("hook", "<p></p>")],
        files: vec![
            KitFile { name: "looks.css", media_type: "text/css; charset=utf-8", bytes: include_bytes!("../../../assets/reader/slide-looks.css") },
            KitFile { name: "mode.js", media_type: script, bytes: mode.as_bytes() },
            KitFile { name: "stage.js", media_type: script, bytes: STAGE.as_bytes() },
        ],
    }
}

/// A folder for one test, with every sign that a path can hold, and the app on a port of its own.
struct Studio {
    folder: PathBuf,
    setup: Setup,
    /// What a page told a test (`scenes::PROBE`).
    told: Arc<std::sync::Mutex<Vec<Value>>>,
}

impl Studio {
    async fn new(mode: &str) -> Self {
        Self::at(std::env::temp_dir().join(format!("distill draw 'Tiếng Việt' 100% %d {}", crate::random_hex(6))), mode).await
    }

    async fn at(folder: PathBuf, mode: &str) -> Self {
        for name in ["work", "temp", "ui"] {
            std::fs::create_dir_all(folder.join(name)).unwrap();
        }
        let state = crate::AppState {
            library: Arc::new(std::sync::RwLock::new((None, folder.clone()))),
            library_gate: Default::default(),
            token: crate::random_hex(32),
            ytdlp_updating: Default::default(),
            illustrations: Default::default(),
            local_files: Default::default(),
            video: Default::default(),
        };
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let told: Arc<std::sync::Mutex<Vec<Value>>> = Arc::default();
        let hear = told.clone();
        let hear = move |body: axum::Json<Value>| async move { hear.lock().unwrap().push(body.0) };
        let app = crate::build_router(state, &folder.join("ui")).route("/told-by-a-page", axum::routing::post(hear));
        tokio::spawn(async move { axum::serve(listener, app).await });
        let setup = Setup { port, kit: kit(mode), temp: folder.join("temp"), limits: Limits::default() };
        Self { folder, setup, told }
    }

    fn work(&self, name: &str) -> PathBuf {
        self.folder.join("work").join(name)
    }

    async fn draw(&self, show: &Value) -> Result<DrawReport, VideoError> {
        self.draw_until(show, None, &|_| {}).await
    }

    async fn draw_until(&self, show: &Value, cancelled: Option<&Cancelled>, progress: &(dyn Fn(u64) + Send + Sync)) -> Result<DrawReport, VideoError> {
        draw_with(&self.setup, show, &browser().unwrap(), &self.work("pictures.h264"), cancelled, progress).await
    }

    /// The browser processes of this studio: the ones that name its folder, and what they started.
    fn browsers(&self) -> Vec<Process> {
        let all = processes();
        let mark = self.folder.file_name().unwrap().to_str().unwrap();
        let mut own: Vec<Process> = all.iter().filter(|process| process.command.contains(mark)).cloned().collect();
        loop {
            let more: Vec<Process> = all
                .iter()
                // A parent that is gone can have had the number of one of ours: a child is not older than its parent.
                .filter(|process| own.iter().any(|known| known.pid == process.parent && known.started <= process.started) && !own.iter().any(|known| known.pid == process.pid))
                .cloned()
                .collect();
            if more.is_empty() {
                return own;
            }
            own.extend(more);
        }
    }

    /// Nothing is left of a drawing that made no video: no file, no profile, and none of the processes it had.
    fn assert_clean(&self, had: &[Process]) {
        assert_eq!(names(&self.folder.join("work")), Vec::<String>::new());
        assert_eq!(names(&self.folder.join("temp")), Vec::<String>::new());
        assert!(self.browsers().is_empty(), "{:?}", self.browsers());
        let now = processes();
        let alive: Vec<_> = had.iter().filter(|process| now.contains(process)).collect();
        assert!(alive.is_empty(), "{alive:?}");
    }
}

impl Drop for Studio {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

fn names(folder: &Path) -> Vec<String> {
    std::fs::read_dir(folder).unwrap().map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned()).collect()
}

#[derive(Clone, Debug, PartialEq)]
struct Process {
    pid: u64,
    parent: u64,
    started: String,
    name: String,
    command: String,
}

/// The browser processes of this computer, the ones of other programs too. They are only looked at.
fn processes() -> Vec<Process> {
    let script = "[Console]::OutputEncoding=[Text.Encoding]::UTF8; ConvertTo-Json -Compress @(Get-CimInstance Win32_Process | Where-Object { $_.Name -match 'edge|chrome|crashpad' } | ForEach-Object { @{p=$_.ProcessId;q=$_.ParentProcessId;s=[string]$_.CreationDate.Ticks;n=$_.Name;c=[string]$_.CommandLine} })";
    let output = std::process::Command::new("powershell").args(["-NoProfile", "-NonInteractive", "-Command", script]).output().unwrap();
    let list: Value = serde_json::from_slice(&output.stdout).unwrap_or(json!([]));
    let text = |value: &Value| value.as_str().unwrap_or_default().to_string();
    list.as_array().unwrap().iter()
        .map(|process| Process {
            pid: process["p"].as_u64().unwrap(), parent: process["q"].as_u64().unwrap(), started: text(&process["s"]), name: text(&process["n"]), command: text(&process["c"]),
        })
        .collect()
}

/// The addresses outside this computer that these processes are connected to.
fn connections(of: &[Process]) -> String {
    let pids = of.iter().map(|process| process.pid.to_string()).collect::<Vec<_>>().join(",");
    let script = format!("Get-NetTCPConnection -OwningProcess {pids} -ErrorAction SilentlyContinue | Where-Object {{ $_.RemoteAddress -notin '127.0.0.1','0.0.0.0','::' }} | ForEach-Object RemoteAddress");
    let output = std::process::Command::new("powershell").args(["-NoProfile", "-NonInteractive", "-Command", &script]).output().unwrap();
    String::from_utf8_lossy(&output.stdout).trim().to_string()
}

/// A show of scenes with these lengths, in pictures.
fn a_show(format: &str, look: &str, colours: Value, frames: &[u64]) -> Value {
    let scenes: Vec<Value> = frames.iter().enumerate()
        .map(|(index, _)| json!({"id": format!("s{:02}", index + 1), "kind": "hook", "texts": {"line": format!("Cảnh {}: rang cà phê thật kỹ", index + 1)}, "status": null, "second": null}))
        .collect();
    let mut start = 0;
    let times: Vec<Value> = frames.iter().map(|frames| { start += frames; json!({"start": start - frames, "frames": frames}) }).collect();
    let (script, timeline) = (json!({"language": "vi", "scenes": scenes}), json!({"fps": 30, "frames": start, "scenes": times}));
    show(crate::video::map::catalogue(), &script, &timeline, format, look, &colours)
}

fn tool(name: &str, arguments: &[&str]) -> Vec<u8> {
    let output = std::process::Command::new(crate::ffmpeg::find(name).unwrap()).args(["-v", "error"]).args(arguments).output().unwrap();
    assert!(output.status.success() && output.stderr.is_empty(), "{name}: {}", String::from_utf8_lossy(&output.stderr));
    output.stdout
}

fn probed(file: &Path) -> Value {
    let entries = "stream=codec_type,codec_name,profile,width,height,r_frame_rate,avg_frame_rate,nb_read_frames,nb_frames,duration,color_space,color_primaries,color_transfer,color_range,has_b_frames:format=duration,size,format_name";
    serde_json::from_slice(&tool("ffprobe", &["-count_frames", "-show_entries", entries, "-of", "json", file.to_str().unwrap()])).unwrap()
}

/// The number that each decoded picture shows.
fn numbers(file: &Path) -> Vec<u64> {
    let pixels = tool("ffmpeg", &["-i", file.to_str().unwrap(), "-vf", "crop=720:60:0:0,scale=12:1:flags=area,format=gray", "-f", "rawvideo", "-"]);
    pixels.chunks(12).map(|row| row.iter().enumerate().map(|(bit, level)| u64::from(*level > 128) << bit).sum()).collect()
}

/// The mean colour of a square of 40 pixels in one decoded picture.
fn colour(file: &Path, frame: u64, x: u64, y: u64) -> [i32; 3] {
    let filter = format!("select=eq(n\\,{frame}),crop=40:40:{x}:{y},scale=in_color_matrix=bt709:out_range=full,format=gbrp,scale=1:1:flags=area,format=rgb24");
    let pixels = tool("ffmpeg", &["-i", file.to_str().unwrap(), "-vf", &filter, "-frames:v", "1", "-f", "rawvideo", "-"]);
    [pixels[0].into(), pixels[1].into(), pixels[2].into()]
}

fn token(look: &str, name: &str) -> [i32; 3] {
    let looks = crate::look_assets()["looks"].as_array().unwrap();
    hex(looks.iter().find(|entry| entry["id"] == look).unwrap()["designed"]["light"][name].as_str().unwrap())
}

fn hex(colour: &str) -> [i32; 3] {
    [1, 3, 5].map(|at| i32::from_str_radix(&colour[at..at + 2], 16).unwrap())
}

fn near(a: [i32; 3], b: [i32; 3]) -> bool {
    a.iter().zip(b).all(|(a, b)| (a - b).abs() <= 6)
}

/// AC-V06, AC-V09: both formats, two looks and a colour that the person changed, silent and with sound. Every picture is
/// in the file once and in its order.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "runs the installed Edge or Chrome and FFmpeg"]
async fn a_show_becomes_an_mp4_with_every_picture_in_order_live() {
    for (format, look, colours, voice) in [
        ("upright", "forest", json!({}), false), ("wide", "maroon", json!({}), true), ("wide", "navy", json!({"accent": "#c81e5a"}), false),
    ] {
        let studio = Studio::new("").await;
        let show = a_show(format, look, colours.clone(), &[90, 101, 109]);
        let told = std::sync::Mutex::new(Vec::new());
        let report = studio.draw_until(&show, None, &|frames| told.lock().unwrap().push(frames)).await.unwrap();
        assert_eq!(report.frames, 300);
        assert!(told.lock().unwrap().is_sorted() && told.lock().unwrap().last() == Some(&300));
        assert_eq!((names(&studio.folder.join("work")), names(&studio.folder.join("temp"))), (vec!["pictures.h264".to_string()], vec![]));

        let sound = studio.work("sound.m4a");
        if voice {
            tool("ffmpeg", &["-f", "lavfi", "-i", "sine=r=48000:d=10", "-ac", "2", "-c:a", "aac", "-f", "ipod", sound.to_str().unwrap()]);
        }
        let video = studio.work("video.mp4");
        mux(&studio.work("pictures.h264"), voice.then_some(sound.as_path()), 300, &video, None).await.unwrap();
        assert!(names(&studio.folder.join("work")).iter().all(|name| !name.ends_with(".part")));
        let probe = probed(&video);
        println!("live {format} {look}: {:.2} s, {probe}", report.seconds);
        let streams = probe["streams"].as_array().unwrap();
        assert_eq!(streams.len(), if voice { 2 } else { 1 });
        let (width, height) = if format == "wide" { (1920, 1080) } else { (1080, 1920) };
        let picture = &streams[0];
        for (name, value) in [
            ("codec_name", json!("h264")), ("width", json!(width)), ("height", json!(height)), ("r_frame_rate", json!("30/1")), ("avg_frame_rate", json!("30/1")),
            ("nb_frames", json!("300")), ("nb_read_frames", json!("300")), ("duration", json!("10.000000")), ("color_space", json!("bt709")),
        ] {
            assert_eq!(picture[name], value, "{name}");
        }
        if voice {
            assert_eq!((streams[1]["codec_name"].as_str(), streams[1]["duration"].as_str()), (Some("aac"), Some("10.000000")));
        }
        assert_eq!(numbers(&video), (0..300).collect::<Vec<_>>());
        let accent = colours["accent"].as_str().map_or_else(|| token(look, "accent"), hex);
        for frame in [3, 150, 299] {
            let (ground, square) = (colour(&video, frame, 900, 100), colour(&video, frame, 230, 330));
            println!("live {look} {frame}: ground {ground:?} accent {square:?}");
            assert!(near(ground, token(look, "surface")), "{look} {frame}: {ground:?}");
            assert!(near(square, accent), "{look} {frame}: {square:?}, not {accent:?}");
        }
    }
}

/// AC-V10, AC-V13: while it draws, the browser has its sandbox on and a profile in the temporary folder. A cancel ends
/// every process of it and leaves no file.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "runs the installed Edge or Chrome"]
async fn the_browser_is_in_its_sandbox_and_gone_after_a_cancel_live() {
    let studio = Studio::new("").await;
    let show = a_show("upright", "forest", json!({}), &[2000]);
    let (stop, drawn) = (Arc::new(AtomicBool::new(false)), AtomicU64::new(0));
    let cancelled: Cancelled = { let stop = stop.clone(); Arc::new(move || stop.load(Ordering::SeqCst)) };
    let look = async {
        while drawn.load(Ordering::SeqCst) == 0 {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        let had = studio.browsers();
        assert_eq!(names(&studio.folder.join("temp")).len(), 1);
        let strange = connections(&had);
        stop.store(true, Ordering::SeqCst);
        assert_eq!(strange, "", "the browser talks to somebody else");
        (had, Instant::now())
    };
    let count = |frames| drawn.store(frames, Ordering::SeqCst);
    let (ended, (had, at)) = tokio::join!(studio.draw_until(&show, Some(&cancelled), &count), look);
    println!("live cancel took {:?}", at.elapsed());
    assert_eq!(ended.unwrap_err(), VideoError::cancelled());
    let kinds: Vec<String> = had.iter().map(|process| {
        let kind = process.command.split("--type=").nth(1).and_then(|rest| rest.split(' ').next()).unwrap_or("browser");
        kind.to_string()
    }).collect();
    println!("live processes {kinds:?}");
    assert!(kinds.iter().any(|kind| kind == "browser") && kinds.iter().any(|kind| kind == "renderer"), "{kinds:?}");
    assert!(had.iter().all(|process| !process.command.contains("no-sandbox")), "{had:?}");
    assert!(at.elapsed() < Duration::from_secs(5));
    studio.assert_clean(&had);
}

/// AC-V07, AC-V11, AC-V12: each way to fail has its code, comes in time, and leaves nothing.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "runs the installed Edge or Chrome"]
async fn every_failure_has_its_code_and_leaves_nothing_live() {
    for (mode, code, says, drawn) in [
        ("lacks", "browser_lacks_feature", "Update", false),
        ("no-encoder", "browser_lacks_feature", "Update", false),
        ("misfit", "text_does_not_fit", "scene 3", false),
        ("still", "drawing_still", "scene 2", true),
        ("dies", "drawing_stopped", "Try again", true),
        ("stalls", "drawing_stopped", "Try again", true),
    ] {
        let mut studio = Studio::new(mode).await;
        studio.setup.limits.quiet = Duration::from_secs(3);
        let began = Instant::now();
        let told = AtomicU64::new(0);
        let error = studio.draw_until(&a_show("wide", "forest", json!({}), &[60, 90, 90]), None, &|frames| told.store(frames, Ordering::SeqCst)).await.unwrap_err();
        println!("live {mode}: {} in {:.1} s, {error:?}", error.code, began.elapsed().as_secs_f64());
        assert_eq!(error.code, code, "{mode}");
        assert!(error.message.contains(says) && !error.message.contains("secret"), "{mode}: {error:?}");
        assert!(drawn || told.load(Ordering::SeqCst) == 0, "{mode}: pictures were sent");
        assert!(began.elapsed() < Duration::from_secs(20), "{mode}");
        studio.assert_clean(&[]);
    }
}

/// What must not fail: a change of one pixel by one shade in a scene, a page that needs 0.7 s for each picture, a hardware
/// encoder that says yes and then fails, and texts that look like a script. The policy of the page holds.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "runs the installed Edge or Chrome"]
async fn no_false_alarm_live() {
    for (mode, frames) in [("faint", vec![60, 91, 90]), ("slow", vec![12]), ("hardware-fails", vec![60, 90]), ("policy", vec![60, 90])] {
        let mut studio = Studio::new(mode).await;
        studio.setup.limits.quiet = Duration::from_secs(6);
        let mut show = a_show("wide", "forest", json!({}), &frames);
        show["scenes"][0]["texts"]["line"] = json!("</script><script>window.RAN=2</script><!-- Tiếng Việt");
        let report = studio.draw(&show).await.unwrap_or_else(|error| panic!("{mode}: {error:?}"));
        println!("live {mode}: {report:?}");
        assert_eq!(report.frames, frames.iter().sum::<u64>(), "{mode}");
        if mode == "hardware-fails" {
            // The software encoder gives the same pictures in the same colours.
            let video = studio.work("video.mp4");
            mux(&studio.work("pictures.h264"), None, 150, &video, None).await.unwrap();
            assert_eq!(numbers(&video), (0..150).collect::<Vec<_>>());
            println!("live software {}", probed(&video));
            let square = colour(&video, 75, 230, 330);
            assert!(near(square, token("forest", "accent")), "{square:?}");
        }
    }
}

/// AC-V06: a stream over the limit is tried once more at half the bit rate, and then it is `too_large`. No file is left.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "runs the installed Edge or Chrome"]
async fn a_stream_over_the_limit_is_no_video_live() {
    let mut studio = Studio::new("").await;
    studio.setup.limits.bytes = 300_000;
    let highest = std::sync::Mutex::new(Vec::new());
    let error = studio.draw_until(&a_show("wide", "forest", json!({}), &[300]), None, &|frames| highest.lock().unwrap().push(frames)).await.unwrap_err();
    assert_eq!(error.code, "too_large");
    studio.assert_clean(&[]);
}

/// AC-V13: the engine is killed in the middle of a drawing: the browser ends with it, and the next drawing removes the
/// profile. The engine is this test program, started again for the helper below.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "runs the installed Edge or Chrome"]
async fn the_browser_dies_with_the_engine_live() {
    let studio = Studio::new("").await;
    let mut engine = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "video::draw::live::helper_that_draws_until_it_is_killed", "--ignored"])
        .env(HELPER, &studio.folder)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let mut had = Vec::new();
    for _ in 0..60 {
        had = studio.browsers();
        if had.iter().any(|process| process.command.contains("--type=renderer")) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    assert!(had.len() >= 3, "{had:?}");
    engine.kill().unwrap();
    engine.wait().unwrap();
    for _ in 0..20 {
        if studio.browsers().is_empty() && !processes().iter().any(|process| had.contains(process)) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert_eq!(names(&studio.folder.join("temp")).len(), 1, "the killed engine could not remove its profile");
    browser::sweep(&studio.folder.join("temp"));
    studio.assert_clean(&had);
}

const HELPER: &str = "DISTILL_TEST_DRAWING";

#[tokio::test(flavor = "multi_thread")]
#[ignore = "only a helper of the test above"]
async fn helper_that_draws_until_it_is_killed() {
    let Some(outer) = std::env::var_os(HELPER).map(PathBuf::from) else { return };
    let mut studio = Studio::at(outer.join("engine"), "").await;
    studio.setup.temp = outer.join("temp");
    let _ = studio.draw(&a_show("wide", "forest", json!({}), &[4000])).await;
}

/// AC-V13: the sandbox as Windows sees it. The page runs in a process with the lowest trust level and a restricted token;
/// a browser that was started without its sandbox has none of that.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "runs the installed Edge or Chrome"]
async fn the_page_runs_with_the_lowest_rights_live() {
    let studio = Studio::new("").await;
    let show = a_show("wide", "forest", json!({}), &[2000]);
    let (stop, drawn) = (Arc::new(AtomicBool::new(false)), AtomicU64::new(0));
    let cancelled: Cancelled = { let stop = stop.clone(); Arc::new(move || stop.load(Ordering::SeqCst)) };
    let look = async {
        while drawn.load(Ordering::SeqCst) == 0 {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        let kinds = studio.browsers().iter().map(|process| {
            let kind = process.command.split("--type=").nth(1).and_then(|rest| rest.split(' ').next()).unwrap_or("browser").to_string();
            (kind, rights(process.pid as u32))
        }).collect::<Vec<_>>();
        stop.store(true, Ordering::SeqCst);
        kinds
    };
    let count = |frames| drawn.store(frames, Ordering::SeqCst);
    let (_, kinds) = tokio::join!(studio.draw_until(&show, Some(&cancelled), &count), look);
    println!("live rights (trust level, restricted) {kinds:x?}");
    let of = |wanted: &str| kinds.iter().filter(|(kind, _)| kind == wanted).map(|(_, rights)| *rights).collect::<Vec<_>>();
    assert!(kinds.iter().all(|(_, rights)| rights.is_some()), "{kinds:x?}");
    assert!(!of("renderer").is_empty() && of("renderer").iter().all(|rights| *rights == Some((0, true))), "{kinds:x?}");
    assert!(of("gpu-process").iter().all(|rights| rights.is_some_and(|(level, _)| level < 0x2000)), "{kinds:x?}");
}

/// The trust level of a process (0 untrusted, 0x1000 low, 0x2000 medium) and whether its token is restricted. It is opened
/// with the right to wait for it too, which the end of a browser needs also for the processes in the sandbox.
fn rights(pid: u32) -> Option<(u32, bool)> {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::Security::{
        GetSidSubAuthority, GetSidSubAuthorityCount, GetTokenInformation, IsTokenRestricted, TokenIntegrityLevel, TOKEN_MANDATORY_LABEL, TOKEN_QUERY,
    };
    use windows_sys::Win32::System::Threading::{OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE};
    // SAFETY: every handle is opened here, checked and closed once; the buffer is aligned and as long as Windows is told,
    // and the label in it is read only after the call succeeded.
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE, 0, pid);
        if process.is_null() {
            return None;
        }
        let mut token = std::ptr::null_mut();
        let opened = OpenProcessToken(process, TOKEN_QUERY, &mut token);
        CloseHandle(process);
        if opened == 0 {
            return None;
        }
        let (mut buffer, mut length) = ([0_u64; 32], 0);
        let read = GetTokenInformation(token, TokenIntegrityLevel, buffer.as_mut_ptr() as _, std::mem::size_of_val(&buffer) as u32, &mut length);
        let restricted = IsTokenRestricted(token) != 0;
        CloseHandle(token);
        if read == 0 {
            return None;
        }
        let sid = (*(buffer.as_ptr() as *const TOKEN_MANDATORY_LABEL)).Label.Sid;
        let last = *GetSidSubAuthorityCount(sid) - 1;
        Some((*GetSidSubAuthority(sid, last as u32), restricted))
    }
}

/// AC-V16: a 90 second video in each format, from the start of the browser to the checked file, with a stage that moves far
/// more than the app's own. AC-V06: it stays under 40 MB although the encoder has to work at its bit rate.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "runs the installed Edge or Chrome and FFmpeg for some minutes"]
async fn ninety_seconds_are_drawn_and_saved_in_under_two_minutes_live() {
    for (mode, format) in [("", "upright"), ("", "wide"), ("busy", "upright"), ("busy", "wide")] {
        let studio = Studio::new(mode).await;
        let sound = studio.work("sound.m4a");
        tool("ffmpeg", &["-f", "lavfi", "-i", "sine=r=48000:d=90", "-ac", "2", "-b:a", "128k", "-c:a", "aac", "-f", "ipod", sound.to_str().unwrap()]);
        let show = a_show(format, "forest", json!({}), &[300; 9]);
        let began = Instant::now();
        let report = studio.draw(&show).await.unwrap();
        let video = studio.work("video.mp4");
        mux(&studio.work("pictures.h264"), Some(&sound), 2700, &video, None).await.unwrap();
        let took = began.elapsed().as_secs_f64();
        println!(
            "live 90 s {format} {mode:?}: drawn in {:.1} s ({:.1} pictures per second), saved after {took:.1} s, {} bytes",
            report.seconds, 2700.0 / report.seconds, video.metadata().unwrap().len(),
        );
        assert!(took < 120.0, "{took}");
        // The small squares lie over the number, so it is read only where nothing covers it.
        if mode.is_empty() {
            assert_eq!(numbers(&video), (0..2700).collect::<Vec<_>>());
        }
    }
}

/// The stretches of sound in a finished video, in seconds: start, end and pitch. The samples stand at the times that the
/// file gives them, and a silence of a fifth of a second parts two stretches.
fn stretches(file: &Path) -> Vec<(f64, f64, f64)> {
    const RATE: usize = 48_000;
    let bytes = tool("ffmpeg", &["-i", file.to_str().unwrap(), "-map", "0:a", "-af", "aresample=async=1:first_pts=0", "-ac", "1", "-ar", "48000", "-f", "f32le", "-"]);
    let samples: Vec<f32> = bytes.chunks_exact(4).map(|four| f32::from_le_bytes(four.try_into().unwrap())).collect();
    let loudest = samples.iter().fold(0_f32, |most, sample| most.max(sample.abs()));
    let mut found: Vec<(usize, usize)> = Vec::new();
    for at in (0..samples.len()).filter(|at| samples[*at].abs() > loudest * 0.2) {
        match found.last_mut() {
            Some((_, end)) if at - *end < RATE / 5 => *end = at,
            _ => found.push((at, at)),
        }
    }
    let time = |at: usize| at as f64 / RATE as f64;
    found.iter()
        .map(|&(start, end)| {
            let rises = samples[start..end].windows(2).filter(|pair| pair[0] < 0.0 && pair[1] >= 0.0).count();
            (time(start), time(end), rises as f64 / time(end - start))
        })
        .collect()
}

/// The time of each decoded picture, as FFprobe reads it.
fn picture_times(file: &Path) -> Vec<f64> {
    let printed = tool("ffprobe", &["-select_streams", "v:0", "-show_entries", "frame=pts_time", "-of", "csv=p=0", file.to_str().unwrap()]);
    String::from_utf8(printed).unwrap().lines().map(|line| line.trim_end_matches(',').parse().unwrap()).collect()
}

/// AC-V06 with the sound track that the app itself makes (task T6), and a length that is no round number of seconds: each
/// voice clip begins with its scene in the finished file. The clips are placed as the job places them; the end card has none.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "runs the installed Edge or Chrome and FFmpeg"]
async fn the_voice_of_a_scene_begins_with_its_picture_live() {
    // Each clip: how long it is, its pitch and its sample rate.
    let clips = [(1.7, 440, 24_000), (2.35, 620, 48_000), (0.9, 880, 22_050), (5.123, 520, 24_000)];
    for (format, scenes) in [("upright", vec![97_u64, 113, 91]), ("wide", vec![400, 333, 251, 343, 100])] {
        let frames: u64 = scenes.iter().sum();
        let seconds = frames as f64 / 30.0;
        let studio = Studio::new("").await;
        let starts: Vec<u64> = scenes.iter().scan(0, |next, length| { *next += length; Some(*next - length) }).collect();
        let voices = &clips[..scenes.len() - 1];
        let placed: Vec<crate::video::sound::Placed> = voices.iter().zip(&starts).enumerate()
            .map(|(index, ((length, pitch, rate), start))| {
                let path = studio.work(&format!("s{:02}.wav", index + 1));
                tool("ffmpeg", &["-f", "lavfi", "-i", &format!("sine=f={pitch}:r={rate}:d={length}"), "-c:a", "pcm_s16le", path.to_str().unwrap()]);
                crate::video::sound::Placed { path, start: *start as f64 / 30.0 }
            })
            .collect();
        let sound = studio.work("sound.m4a");
        crate::video::sound::track(&placed, None, seconds, &sound, None).await.unwrap();
        studio.draw(&a_show(format, "forest", json!({}), &scenes)).await.unwrap();

        let pictures = studio.work("pictures.h264");
        let (video, silent) = (studio.work("video.mp4"), studio.work("silent.mp4"));
        mux(&pictures, Some(&sound), frames, &video, None).await.unwrap();
        mux(&pictures, None, frames, &silent, None).await.unwrap();

        for (file, tracks) in [(&video, 2), (&silent, 1)] {
            let probe = probed(file);
            println!("live {format} {frames}: {probe}");
            let streams = probe["streams"].as_array().unwrap();
            assert_eq!(streams.len(), tracks);
            let length = |stream: &Value| stream["duration"].as_str().unwrap().parse::<f64>().unwrap();
            assert_eq!((&streams[0]["codec_name"], &streams[0]["nb_read_frames"]), (&json!("h264"), &json!(frames.to_string())));
            assert!((length(&streams[0]) - seconds).abs() < 1e-5, "the pictures last {}, not {seconds}", length(&streams[0]));
            if let Some(track) = streams.get(1) {
                assert_eq!((&track["codec_type"], &track["codec_name"]), (&json!("audio"), &json!("aac")));
                let short = seconds - length(track);
                println!("live {format} {frames}: the sound is {:.3} ms shorter than the pictures", short * 1000.0);
                assert!((-1e-6..=1024.0 / 48_000.0).contains(&short), "{short}");
            }
        }

        let (numbers, times) = (numbers(&video), picture_times(&video));
        assert_eq!((numbers.len() as u64, times.len() as u64), (frames, frames));
        let heard = stretches(&video);
        assert_eq!(heard.len(), voices.len(), "{heard:?}");
        for (index, ((from, to, pitch), (length, wanted, _))) in heard.iter().zip(voices).enumerate() {
            let shown = times[numbers.iter().position(|number| *number == starts[index]).unwrap()];
            let start = starts[index] as f64 / 30.0;
            println!(
                "live {format} {frames} scene {}: starts at {start:.4} s, picture at {shown:.4} s, voice from {from:.4} s ({:+.2} ms) to {to:.4} s, {pitch:.0} Hz",
                index + 1, (from - start) * 1000.0,
            );
            assert!((shown - start).abs() < 1e-4, "{shown} {start}");
            assert!((from - start).abs() < 0.03, "{from} {start}");
            assert!((to - start - length).abs() < 0.03, "{to}");
            assert!((pitch - f64::from(*wanted)).abs() < 10.0, "scene {} has the voice of another one: {pitch}", index + 1);
        }
        // The end card has a picture and no voice.
        let last = *starts.last().unwrap();
        let shown = times[numbers.iter().position(|number| *number == last).unwrap()];
        assert!((shown - last as f64 / 30.0).abs() < 1e-4);
    }
}

mod scenes;
