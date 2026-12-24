//! The real scenes on the way of the app, up to the finished MP4. What a test says about a picture it reads from the MP4.

use super::*;

/// A script of the page beside the real kit. It tells a test what the stage has set: the texts of each scene, and for the
/// frames in `window.LOOK_AT` the tones of the ground and the places of the body and the words. `window.HOLD` is a scene
/// (from 0) that this script keeps still.
const PROBE: &str = r#"
(() => {
  const { build, seek } = VideoStage, tell = (what) => fetch('/told-by-a-page', { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify(what) });
  let show, root;
  const box = (element) => { const o = root.getBoundingClientRect(), b = element.getBoundingClientRect(); return [b.left - o.left, b.top - o.top, b.right - o.left, b.bottom - o.top]; };
  // One gradient text as a colour at a point: the lights from the front to the back, and the ground below them.
  const parts = (text) => text.match(/(?:radial|linear)-gradient\((?:[^()]|\([^()]*\))*\)/g);
  const colours = (text) => [...text.matchAll(/rgba?\(([^)]*)\)\s*([\d.]+)?/g)].map(([, c, at]) => ({ c: c.split(',').map(Number), at: Number(at) / 100 }));
  function ground(text, x, y) {
    const layers = parts(text), last = colours(layers.pop()), angle = (Number(/linear-gradient\(([\d.]+)deg/.exec(text)[1]) * Math.PI) / 180;
    const length = Math.abs(show.width * Math.sin(angle)) + Math.abs(show.height * Math.cos(angle));
    const share = Math.min(1, Math.max(0, ((x - show.width / 2) * Math.sin(angle) - (y - show.height / 2) * Math.cos(angle)) / length + 0.5));
    let colour = [0, 1, 2].map((i) => last[0].c[i] + (last[1].c[i] - last[0].c[i]) * share);
    for (const layer of layers.reverse()) {
      const [, radius, left, top] = /(?:circle )?([\d.]+)px at (-?[\d.]+)px (-?[\d.]+)px/.exec(layer).map(Number), stops = colours(layer);
      const at = Math.hypot(x - left, y - top) / radius;
      const next = stops.findIndex((stop) => stop.at >= at);
      if (next < 0) continue;
      const a = stops[Math.max(0, next - 1)], b = stops[next], part = b.at === a.at ? 0 : (at - a.at) / (b.at - a.at);
      const strength = (a.c[3] ?? 1) + ((b.c[3] ?? 1) - (a.c[3] ?? 1)) * part;
      colour = colour.map((under, i) => under + (b.c[i] - under) * strength);
    }
    return colour;
  }
  function look(frame) {
    const skies = [...root.querySelectorAll('.video-sky')].filter((sky) => sky.style.display !== 'none');
    const image = getComputedStyle(skies[0]).backgroundImage, body = root.querySelector('.video-body.is-first > i'), style = getComputedStyle(root);
    const scene = [...root.querySelectorAll('.video-scene')].findIndex((one) => one.style.display !== 'none');
    const covered = [...root.querySelectorAll('.video-body, .video-far > i, .video-ring, .video-moon, .video-head, .video-word, .video-chips, .video-sign')]
      .filter((part) => part.offsetWidth).map(box);
    const free = [];
    for (let y = 20; y < show.height; y += 60) for (let x = 20; x < show.width; x += 60) {
      if (!covered.some(([l, t, r, b]) => x > l - 40 && x < r + 40 && y > t - 40 && y < b + 40)) free.push([x, y, ...ground(image, x, y)]);
    }
    // Where the gradient of the body has the plain strong colour: at `--core` on the line from the shine to the far side.
    const percent = (name) => style.getPropertyValue(name).split(' ').map((part) => parseFloat(part) / 100), [sx, sy] = percent('--shine'), [core] = percent('--core');
    const reach = core * Math.hypot(1 - sx, 1 - sy), dark = core > 0.5, [wx, wy] = dark ? [0.35, 0.61] : [0.25, 0.36], [l, t, r, b] = box(body);
    const strong = [l + (r - l) * (sx + (reach * wx) / Math.hypot(wx, wy)), t + (b - t) * (sy + (reach * wy) / Math.hypot(wx, wy))];
    const one = getComputedStyle(root).getPropertyValue('--strong');
    const ends = colours(parts(image).at(-1)).map(({ c }) => c), chips = [...root.querySelectorAll('.video-scene')[scene].querySelectorAll('.video-chip')];
    const on = chips.map((chip) => colours(getComputedStyle(chip).borderLeftColor)[0].c);
    return { frame, scene, skies: skies.length, ends, free, strong: { at: strong, colour: colours(one)[0]?.c }, chips: chips.map(box), on };
  }
  VideoStage.build = async (given, at) => {
    await build(given, at);
    [show, root] = [given, at];
    const plain = (element) => element.textContent;
    await tell({
      scenes: [...at.querySelectorAll('.video-scene')].map((scene) => ({
        kind: scene.dataset.kind, chips: [...scene.querySelectorAll('.video-chip')].map(plain), texts: [...scene.querySelectorAll('[data-slot]')].map(plain),
        faces: [...new Set([...scene.querySelectorAll('.video-title')].map((title) => getComputedStyle(title).fontFamily))],
      })),
      loaded: [...document.fonts].filter((font) => font.status === 'loaded').map((font) => font.family.replaceAll('"', '')),
    });
  };
  VideoStage.seek = (frame) => {
    const scene = show?.scenes[window.HOLD];
    seek(scene && frame >= scene.start && frame < scene.start + scene.frames ? scene.start : frame);
    if (window.LOOK_AT.includes(frame)) try { tell(look(frame)); } catch (error) { tell({ frame, error: String(error.stack) }); }
  };
})();
"#;

/// The kit of the app with the probe behind it.
fn probed_kit(look_at: &[u64], hold: Option<usize>) -> Kit {
    let mut kit = kit_of_the_app();
    let script = format!("window.LOOK_AT = {}; window.HOLD = {};\n{PROBE}", json!(look_at), json!(hold));
    kit.files.push(KitFile { name: "probe.js", media_type: "text/javascript; charset=utf-8", bytes: Box::leak(script.into_bytes().into_boxed_slice()) });
    kit
}

/// The sample texts of the design skill: `limit` (each text at its limit) or `usual`.
fn samples(set: &str) -> Value {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../.claude/skills/video-design/samples.json");
    let all: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    let mut samples = all[set].clone();
    if samples["source"].is_null() {
        let long = |most: usize| all["passage"].as_str().unwrap().chars().take(most).collect::<String>().trim_end().to_string();
        samples["source"] = json!({"title": long(160), "source": long(120)});
    }
    samples
}

/// Nine scenes: all kinds, and the idea in its four compositions.
const FILM: [&str; 9] = ["hook", "idea", "idea", "steps", "quote", "idea", "idea", "takeaway", "source"];

/// The scenes of a script with sample texts, and a status and a time for the units.
fn film(set: &str) -> Vec<Value> {
    let samples = samples(set);
    let mut ideas = 0;
    FILM.iter().enumerate()
        .map(|(index, kind)| {
            let mut texts = samples[kind].clone();
            if let Some(several) = texts.as_array() {
                texts = several[ideas % several.len()].clone();
                ideas += 1;
            }
            let unit = ["idea", "steps", "quote"].contains(kind);
            let status = if !unit { Value::Null } else if index % 2 == 1 { json!("inference") } else { json!("uncertain") };
            json!({"id": format!("s{:02}", index + 1), "kind": kind, "texts": texts, "status": status, "second": if unit { json!(754.0 + index as f64) } else { Value::Null }})
        })
        .collect()
}

fn show_of(scenes: &[Value], language: &str, format: &str, look: &str, colours: Value, length: u64) -> Value {
    let times: Vec<Value> = (0..scenes.len() as u64).map(|index| json!({"start": index * length, "frames": length})).collect();
    let timeline = json!({"fps": 30, "frames": length * scenes.len() as u64, "scenes": times});
    show(crate::video::map::catalogue(), &json!({"language": language, "scenes": scenes}), &timeline, format, look, &colours)
}

impl Studio {
    /// Exactly what the video job calls, with the real kit, limits and temporary folder.
    async fn by_the_app(&self, show: &Value) -> Result<DrawReport, VideoError> {
        served_at(self.setup.port);
        super::super::draw(show, &browser().unwrap(), &self.work("pictures.h264"), None, &|_| {}).await
    }

    /// The finished file of a show, with no sound.
    async fn video(&self, show: &Value) -> PathBuf {
        let video = self.work("video.mp4");
        mux(&self.work("pictures.h264"), None, show["frames"].as_u64().unwrap(), &video, None).await.unwrap();
        video
    }

    /// Draws with the probe and gives the finished file, what the page said about its scenes, and about each frame.
    async fn probed(show: &Value, look_at: &[u64]) -> (Self, PathBuf, Value, Vec<Value>) {
        let mut studio = Self::new("").await;
        studio.setup.kit = probed_kit(look_at, None);
        studio.draw(show).await.unwrap();
        let video = studio.video(show).await;
        let mut told = studio.told.lock().unwrap().clone();
        let page = told.remove(0);
        told.sort_by_key(|look| look["frame"].as_u64());
        told.dedup_by_key(|look| look["frame"].as_u64());
        assert_eq!(told.len(), look_at.len(), "the page did not tell about every frame");
        assert!(told.iter().all(|look| look["error"].is_null()), "{told:?}");
        (studio, video, page, told)
    }
}

/// One picture of a finished video.
struct Picture {
    width: usize,
    bytes: Vec<u8>,
}

impl Picture {
    fn of(video: &Path, frame: u64, show: &Value) -> Self {
        Self::several(video, &[frame], show).remove(0)
    }

    /// Some pictures of a video, from one pass through the file. `frames` go up.
    fn several(video: &Path, frames: &[u64], show: &Value) -> Vec<Self> {
        let chosen = frames.iter().map(|frame| format!("eq(n\\,{frame})")).collect::<Vec<_>>().join("+");
        let count = frames.len().to_string();
        let filter = format!("select={chosen},scale=in_color_matrix=bt709:in_range=tv:out_range=full:flags=accurate_rnd+full_chroma_int,format=gbrp,format=rgb24");
        let bytes = tool("ffmpeg", &["-i", video.to_str().unwrap(), "-vf", &filter, "-fps_mode", "passthrough", "-frames:v", &count, "-f", "rawvideo", "-"]);
        let (width, height) = (show["width"].as_u64().unwrap() as usize, show["height"].as_u64().unwrap() as usize);
        assert_eq!(bytes.len(), width * height * 3 * frames.len());
        bytes.chunks(width * height * 3).map(|bytes| Self { width, bytes: bytes.to_vec() }).collect()
    }

    /// The largest difference of one colour part to another picture, in steps of 255, and the number of pixels that differ.
    fn largest_difference(&self, other: &Self) -> (u8, usize) {
        assert_eq!((self.width, self.bytes.len()), (other.width, other.bytes.len()));
        let pixels = self.bytes.chunks(3).zip(other.bytes.chunks(3));
        let steps = pixels.map(|(a, b)| a.iter().zip(b).map(|(a, b)| a.abs_diff(*b)).max().unwrap());
        steps.fold((0, 0), |(largest, count), step| (largest.max(step), count + usize::from(step > 0)))
    }

    /// The mean of 7 x 7 pixels round a point.
    fn at(&self, x: f64, y: f64) -> [f64; 3] {
        let (x, y) = (x.round() as usize, y.round() as usize);
        let mut sum = [0.0; 3];
        for row in y - 3..=y + 3 {
            for column in x - 3..=x + 3 {
                (0..3).for_each(|part| sum[part] += f64::from(self.bytes[(row * self.width + column) * 3 + part]) / 49.0);
            }
        }
        sum
    }

    /// The mean difference to another picture in a box, in steps of 256.
    fn difference(&self, other: &Self, [left, top, right, bottom]: [usize; 4]) -> f64 {
        let (mut sum, mut count) = (0.0, 0.0);
        for row in top..bottom {
            for at in (row * self.width + left) * 3..(row * self.width + right) * 3 {
                sum += (f64::from(self.bytes[at]) - f64::from(other.bytes[at])).abs();
                count += 1.0;
            }
        }
        sum / count
    }
}

fn three(value: &Value) -> [f64; 3] {
    [0, 1, 2].map(|part| value[part].as_f64().unwrap())
}

fn apart(a: [f64; 3], b: [f64; 3]) -> f64 {
    a.iter().zip(b).map(|(a, b)| (a - b).abs()).fold(0.0, f64::max)
}

/// A folder for pictures that a person looks at, when `DISTILL_TEST_PICTURES` names one.
fn keep(video: &Path, name: &str) {
    if let Some(folder) = std::env::var_os("DISTILL_TEST_PICTURES") {
        std::fs::copy(video, Path::new(&folder).join(name)).unwrap();
    }
}

fn flat(texts: &Value) -> Vec<String> {
    let mut found = Vec::new();
    for text in texts.as_object().unwrap().values() {
        match text {
            Value::Array(list) => found.extend(list.iter().map(|text| text.as_str().unwrap().to_string())),
            text => found.push(text.as_str().unwrap().to_string()),
        }
    }
    found.sort();
    found
}

/// AC-V07: with every text at its limit, a video of all kinds is made in both formats. The page holds each text whole, and
/// the look with a typeface of its own has it loaded.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "runs the installed Edge or Chrome and FFmpeg"]
async fn every_text_at_its_limit_gives_a_video_live() {
    for (format, look) in [("upright", "maroon"), ("wide", "maroon"), ("upright", "contrast"), ("wide", "editorial")] {
        let scenes = film("limit");
        let show = show_of(&scenes, "vi", format, look, json!({}), 100);
        let (studio, video, page, _) = Studio::probed(&show, &[]).await;
        for (scene, drawn) in scenes.iter().zip(page["scenes"].as_array().unwrap()) {
            let mut texts: Vec<String> = drawn["texts"].as_array().unwrap().iter().map(|text| text.as_str().unwrap().trim().to_string()).collect();
            texts.sort();
            assert_eq!((scene["kind"].as_str(), texts), (drawn["kind"].as_str(), flat(&scene["texts"])));
        }
        if look == "maroon" {
            assert!(page["loaded"].as_array().unwrap().contains(&json!("Bricolage Grotesque")), "{}", page["loaded"]);
            assert!(page["scenes"][0]["faces"][0].as_str().unwrap().contains("Bricolage Grotesque"), "{page}");
        }
        assert_eq!(probed(&video)["streams"][0]["nb_read_frames"], "900");
        keep(&video, &format!("limit-{format}-{look}.mp4"));
        drop(studio);
    }
}

/// AC-V07: a text that cannot fit ends the drawing of the app with its code, and leaves nothing.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "runs the installed Edge or Chrome"]
async fn a_text_that_cannot_fit_gives_no_video_live() {
    for format in ["upright", "wide"] {
        let studio = Studio::new("").await;
        let mut scenes = film("usual");
        scenes[3]["texts"]["step"][1] = json!("Chuyển những trường hợp nghiêm trọng ".repeat(30));
        let error = studio.by_the_app(&show_of(&scenes, "vi", format, "forest", json!({}), 90)).await.unwrap_err();
        assert_eq!(error.code, "text_does_not_fit");
        assert!(error.message.contains("scene 4") && !error.message.contains("Chuyển"), "{error:?}");
        studio.assert_clean(&[]);
    }
}

/// AC-V08: the time and the status of a scene stand on the page in the language of the script, and can be seen in the
/// picture; a scene without them has none. A time is written as in the reader of the app: 0:07.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "runs the installed Edge or Chrome and FFmpeg"]
async fn the_time_and_the_status_are_in_the_picture_live() {
    for (format, language, words) in [
        ("upright", "vi", [vec!["Suy luận", "Nguồn 12:34"], vec!["Chưa chắc chắn", "Nguồn 1:02:05"], vec!["Nguồn 0:07"]]),
        ("wide", "en", [vec!["Inference", "Source 12:34"], vec!["Uncertain", "Source 1:02:05"], vec!["Source 0:07"]]),
    ] {
        let with = |chips: bool| {
            let mut scenes: Vec<Value> = film("usual").drain(..5).collect();
            for (index, (status, second)) in [(json!("inference"), json!(754.9)), (json!("uncertain"), json!(3725.0)), (json!("supported"), json!(7.2))].into_iter().enumerate() {
                scenes[index + 1]["status"] = if chips { status } else { Value::Null };
                scenes[index + 1]["second"] = if chips { second } else { Value::Null };
            }
            (scenes[4]["status"], scenes[4]["second"]) = (Value::Null, Value::Null);
            show_of(&scenes, language, format, "forest", json!({}), 90)
        };
        let frames = [150, 240, 330, 420];
        let (_one, marked, page, looks) = Studio::probed(&with(true), &frames).await;
        let (_two, plain, bare, _) = Studio::probed(&with(false), &frames).await;
        let chips = |page: &Value| page["scenes"].as_array().unwrap().iter().map(|scene| scene["chips"].clone()).collect::<Vec<_>>();
        assert_eq!(chips(&page), [json!([]), json!(words[0]), json!(words[1]), json!(words[2]), json!([])]);
        assert!(chips(&bare).iter().all(|chips| *chips == json!([])), "{bare}");
        let show = with(true);
        for (look, frame) in looks.iter().zip(frames).take(3) {
            let (marked, plain) = (Picture::of(&marked, frame, &show), Picture::of(&plain, frame, &show));
            let corner = marked.difference(&plain, [0, 0, 80, 80]);
            assert!(corner < 2.0, "{corner}");
            let chips = look["chips"].as_array().unwrap();
            for (chip, on) in chips.iter().zip(look["on"].as_array().unwrap()) {
                let area = [0, 1, 2, 3].map(|side| chip[side].as_f64().unwrap() as usize);
                let here = marked.difference(&plain, area);
                println!("live {format} frame {frame}: the chip at {area:?} differs by {here:.1}, a corner by {corner:.2}");
                assert!(here > 10.0, "{here}");
                // The label is filled with the colour of the words. The time, always the last one, has only a line around it.
                if chips.len() == 2 && chip == &chips[0] {
                    let seen = marked.at(area[0] as f64 + 12.0, (area[1] + area[3]) as f64 / 2.0);
                    assert!(apart(seen, three(on)) <= NEAR, "{seen:?} {on}");
                }
            }
        }
        assert_eq!(looks[3]["chips"], json!([]));
        // The scene without a time and a status is the same picture in both.
        let last = Picture::of(&marked, 420, &show).difference(&Picture::of(&plain, 420, &show), [0, 0, 1000, 1000]);
        println!("live {format} frame 420, no chips in both: {last:.2}");
        assert!(last < 1.0, "{last}");
        keep(&marked, &format!("chips-{format}-{language}.mp4"));
    }
}

/// AC-V09: in pictures of the finished file, the ground has the tones that the stage mixes from the tokens of the look, and
/// the body has its strong colour. The same scene in two looks is clearly another picture. A changed colour counts.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "runs the installed Edge or Chrome and FFmpeg"]
async fn the_ground_and_the_body_have_the_tones_of_the_look_live() {
    let mix = |a: [i32; 3], b: [i32; 3], share: f64| [0, 1, 2].map(|part| f64::from(a[part]) * share + f64::from(b[part]) * (1.0 - share));
    let float = |colour: [i32; 3]| colour.map(f64::from);
    for format in ["upright", "wide"] {
        // Hook on night, idea on dawn, idea on deep, steps on mist: the middle of each scene.
        let frames = [45, 135, 225, 315];
        let mut films = Vec::new();
        for (look, colours) in [("forest", json!({})), ("maroon", json!({})), ("forest", json!({"feature": "#3a1e5c", "data-2": "#1f9aa8"}))] {
            let mut scenes = film("usual");
            scenes.truncate(4);
            let show = show_of(&scenes, "vi", format, look, colours.clone(), 90);
            let (studio, video, _, looks) = Studio::probed(&show, &frames).await;
            let changed = |name: &str| colours[name].as_str().map_or_else(|| token(look, name), hex);
            // The strong colour of the look (first lines of `stage.css`), from its tokens.
            let strong = match look {
                "maroon" => mix(token(look, "warning-bg"), token(look, "data-4"), 0.6),
                _ => float(changed("data-2")),
            };
            let mut worst = 0.0_f64;
            for (look_at, frame) in looks.iter().zip(frames) {
                assert_eq!(look_at["skies"], 1, "a frame in the middle of a scene");
                let picture = Picture::of(&video, frame, &show);
                let free = look_at["free"].as_array().unwrap();
                assert!(free.len() >= 10, "{} free places", free.len());
                let mut far = 0.0_f64;
                for place in free {
                    let expected = [2, 3, 4].map(|part| place[part].as_f64().unwrap());
                    let (x, y) = (place[0].as_f64().unwrap(), place[1].as_f64().unwrap());
                    far = far.max(apart(picture.at(x, y), expected));
                }
                worst = worst.max(far);
                println!("live {format} {look} {colours} frame {frame}: {} places of the ground, at most {far:.1} steps away; ends {}", free.len(), look_at["ends"]);
                assert!(far <= NEAR, "{far}");
            }
            // The tones come from the tokens: the dark ground goes from `night` to `deep`, and `deep` is the token itself.
            let deep = float(changed("feature"));
            for (scene, end) in [(0, 1), (2, 0)] {
                assert!(made_readable(deep, three(&looks[scene]["ends"][end])), "{} is not {deep:?}", looks[scene]["ends"][end]);
            }
            let body = &looks[0]["strong"];
            let set = three(&body["colour"]);
            assert!(made_readable(strong, set), "{set:?} does not come from {strong:?}");
            let seen = Picture::of(&video, frames[0], &show).at(body["at"][0].as_f64().unwrap(), body["at"][1].as_f64().unwrap());
            println!("live {format} {look} {colours}: body {seen:.1?}, the stage has {set:.0?} and the tokens {strong:.1?}; worst ground {worst:.1}");
            assert!(apart(seen, set) <= NEAR, "{seen:?} {set:?}");
            keep(&video, &format!("tones-{format}-{look}{}.mp4", if colours == json!({}) { "" } else { "-changed" }));
            films.push((studio, video, show));
        }
        let (width, height) = (films[0].2["width"].as_u64().unwrap() as usize, films[0].2["height"].as_u64().unwrap() as usize);
        for frame in frames {
            let pictures: Vec<Picture> = films.iter().map(|(_, video, show)| Picture::of(video, frame, show)).collect();
            let [other, changed] = [1, 2].map(|at| pictures[0].difference(&pictures[at], [0, 0, width, height]));
            println!("live {format} frame {frame}: forest and maroon differ by {other:.1}, forest and its changed colours by {changed:.1}");
            // A light ground has neither of the two changed colours; there only the shapes change.
            assert!(other > 25.0 && changed > 8.0, "{other} {changed}");
        }
    }
}

/// The stage moves a tone to black or to white in steps of 4% until the text on it is readable. More than a quarter of the
/// way would be another colour.
fn made_readable(token: [f64; 3], tone: [f64; 3]) -> bool {
    [0.0, 255.0].iter().any(|end| (0..=6).any(|step| apart(token.map(|part| part + (end - part) * 0.04 * f64::from(step)), tone) <= 1.0))
}

/// How far a colour may be from its value after the encoder, in steps of 256. Measured on 2026-12-23 over the three films in
/// both formats: at most 2.6 on the ground and 1.4 on the body.
const NEAR: f64 = 4.0;

/// AC-V11: the shortest scenes of every kind, the takeaway among them, raise no false alarm on the way of the app; and one
/// of the real scenes that stands still is found.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "runs the installed Edge or Chrome"]
async fn the_real_scenes_move_and_a_still_one_is_found_live() {
    for (format, look) in [("upright", "forest"), ("wide", "slate"), ("upright", "contrast"), ("wide", "maroon")] {
        let studio = Studio::new("").await;
        let show = show_of(&film("usual"), "vi", format, look, json!({}), 90);
        assert_eq!(studio.by_the_app(&show).await.unwrap().frames, 810);
    }
    for scene in [1, 7, 8] {
        let mut studio = Studio::new("").await;
        studio.setup.kit = probed_kit(&[], Some(scene));
        let error = studio.draw(&show_of(&film("usual"), "vi", "wide", "forest", json!({}), 90)).await.unwrap_err();
        assert_eq!(error.code, "drawing_still");
        assert!(error.message.contains(&format!("scene {}", scene + 1)), "{error:?}");
        studio.assert_clean(&[]);
    }
}

#[test]
fn the_largest_difference_and_the_pixels_that_differ_are_counted() {
    let picture = |bytes: [u8; 12]| Picture { width: 2, bytes: bytes.to_vec() };
    let one = picture([10, 10, 10, 0, 0, 0, 255, 255, 255, 7, 7, 7]);
    let other = picture([10, 12, 11, 0, 0, 0, 255, 250, 255, 7, 7, 7]);
    assert_eq!(one.largest_difference(&other), (5, 2));
    assert_eq!(other.largest_difference(&one), (5, 2));
    assert_eq!(one.largest_difference(&one), (0, 0));
}

/// AC-V24: the same show drawn twice on the way of the app gives the same pictures. When it does not, both films stay in
/// `DISTILL_TEST_PICTURES` (or in the temporary folder), and each picture that differs is printed with its numbers.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "runs the installed Edge or Chrome and FFmpeg"]
async fn the_same_show_gives_the_same_pictures_live() {
    let show = show_of(&film("usual"), "vi", "upright", "maroon", json!({}), 90);
    let (mut sums, mut studios) = (Vec::new(), Vec::new());
    for _ in 0..2 {
        let studio = Studio::new("").await;
        studio.by_the_app(&show).await.unwrap();
        let printed = tool("ffmpeg", &["-i", studio.work("pictures.h264").to_str().unwrap(), "-f", "framemd5", "-"]);
        let lines: Vec<String> = String::from_utf8(printed).unwrap().lines().filter(|line| !line.starts_with('#')).map(|line| line.rsplit(',').next().unwrap().trim().to_string()).collect();
        assert_eq!(lines.len(), 810);
        sums.push(lines);
        studios.push(studio);
    }
    let different: Vec<u64> = (0..810).filter(|frame| sums[0][*frame as usize] != sums[1][*frame as usize]).collect();
    println!("live {} of 810 decoded pictures differ between two drawings", different.len());
    if !different.is_empty() {
        let parent = std::env::var_os("DISTILL_TEST_PICTURES").map_or_else(std::env::temp_dir, PathBuf::from);
        let folder = parent.join(format!("same-show-{}", crate::random_hex(4)));
        std::fs::create_dir_all(&folder).unwrap();
        let films = [0, 1].map(|at| folder.join(format!("drawing-{}.h264", at + 1)));
        for (studio, film) in studios.iter().zip(&films) {
            std::fs::copy(studio.work("pictures.h264"), film).unwrap();
        }
        println!("live both films are in {}", folder.display());
        // A few at a time: a picture is 6 MB.
        for frames in different.chunks(20) {
            let [one, other] = films.each_ref().map(|film| Picture::several(film, frames, &show));
            for ((frame, one), other) in frames.iter().zip(&one).zip(&other) {
                let (largest, pixels) = one.largest_difference(other);
                println!("live picture {frame}, scene {}: the largest difference is {largest} of 255, {pixels} pixels differ", frame / 90 + 1);
            }
        }
    }
    assert!(different.is_empty(), "{} of 810 pictures differ", different.len());
}
