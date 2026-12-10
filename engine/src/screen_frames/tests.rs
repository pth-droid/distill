//! Tests of the frame store (task F5). Every picture is drawn by `test_pictures`; none is cut from a video.

use std::sync::Arc;

use super::*;
use crate::screen_job::fake::{drawn_bytes, FakeTools};
use crate::screen_job::ScreenTools;
use crate::test_pictures::{encode, slide_jpeg, Gray, Row};

fn folder() -> PathBuf {
    let folder = std::env::temp_dir().join(format!("distill-frames-{}", crate::random_hex(8)));
    std::fs::create_dir_all(&folder).unwrap();
    folder
}

fn drawn(seed: u64) -> Vec<u8> {
    slide_jpeg(320, 184, seed, &[Row { figure: "42", struck_out: false }], b"")
}

fn addition(id: &str, second: f64) -> Value {
    json!({"id": "screen_add_0001", "kind": "detail", "screen_id": id, "second": second})
}

fn files(folder: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(folder.join(DIR))
        .map(|entries| entries.flatten().map(|entry| entry.file_name().to_string_lossy().to_string()).collect())
        .unwrap_or_default();
    names.sort();
    names
}

#[test]
fn the_size_of_a_drawn_frame_is_read_from_its_markers() {
    assert_eq!(jpeg_size(&drawn(1)), Ok((320, 184)));
    assert_eq!(jpeg_size(&drawn_bytes(30.0)), Ok((320, 184)));
}

#[test]
fn a_file_that_is_not_a_whole_jpeg_of_the_allowed_size_is_not_a_frame() {
    let good = drawn(1);
    assert_eq!(jpeg_size(b""), Err(Refusal::NotJpeg));
    assert_eq!(jpeg_size(b"<html><script>alert(1)</script></html>"), Err(Refusal::NotJpeg));
    assert_eq!(jpeg_size(&good[..good.len() - 2]), Err(Refusal::NotJpeg), "a file cut short has no end marker");
    let mut no_header = vec![0xFF, 0xD8, 0xFF, 0xDA, 0x00, 0x02, 0xFF, 0xD9];
    assert_eq!(jpeg_size(&no_header), Err(Refusal::NotJpeg), "a scan before any frame header");
    no_header.truncate(2);
    assert_eq!(jpeg_size(&no_header), Err(Refusal::NotJpeg));
    // Bigger than the cap, whatever it holds.
    let mut big = good.clone();
    big.splice(big.len() - 2..big.len() - 2, std::iter::repeat(0u8).take(MAX_KEPT_FRAME_BYTES));
    assert_eq!(jpeg_size(&big), Err(Refusal::TooBig));
    // More pixels than 1280 x 720.
    let wide = encode(&Gray::new(1296, 80, 200), b"");
    assert_eq!(jpeg_size(&wide), Err(Refusal::TooLarge));
    let tall = encode(&Gray::new(80, 728, 200), b"");
    assert_eq!(jpeg_size(&tall), Err(Refusal::TooLarge));
    // The limit itself is allowed.
    assert_eq!(jpeg_size(&encode(&Gray::new(1280, 720, 200), b"")), Ok((1280, 720)));
}

#[test]
fn a_file_name_comes_only_from_the_screen_id_of_the_app() {
    let piece = Path::new("jobs").join("job");
    assert_eq!(frame_path(&piece, "screen-000012"), Some(piece.join(DIR).join("screen-000012.jpg")));
    for bad in ["", "screen-", "screen-1234567890", "../screen-000001", "screen-000001/../x", "screen-0000a1", "SCREEN-000001", "screen-000001.jpg", "..\\x", "C:\\x"] {
        assert_eq!(frame_path(&piece, bad), None, "{bad:?} names no frame");
    }
}

#[test]
fn a_frame_is_saved_in_the_piece_after_the_checks_and_not_before() {
    let piece = folder();
    assert_eq!(keep_bytes(&piece, "screen-000001", b"not a picture"), Err(Refusal::NotJpeg));
    assert_eq!(keep_bytes(&piece, "../escape", &drawn(1)), Err(Refusal::Name));
    assert!(files(&piece).is_empty(), "a refused frame leaves no file");
    keep_bytes(&piece, "screen-000001", &drawn(1)).unwrap();
    assert_eq!(files(&piece), vec!["screen-000001.jpg"]);
    assert_eq!(std::fs::read(piece.join(DIR).join("screen-000001.jpg")).unwrap(), drawn(1));
    std::fs::remove_dir_all(piece).unwrap();
}

#[test]
fn a_file_of_a_cut_is_read_only_up_to_the_cap() {
    let piece = folder();
    let from = piece.join("cut.jpg");
    std::fs::write(&from, vec![0u8; MAX_KEPT_FRAME_BYTES * 3]).unwrap();
    assert_eq!(keep_file(&piece, "screen-000001", &from), Err(Refusal::TooBig));
    assert_eq!(keep_file(&piece, "screen-000001", &piece.join("missing.jpg")), Err(Refusal::Disk));
    assert!(files(&piece).is_empty());
    std::fs::remove_dir_all(piece).unwrap();
}

#[test]
fn the_page_gets_a_frame_only_for_a_piece_with_additions_and_only_the_cited_ones() {
    let piece = folder();
    keep_bytes(&piece, "screen-000001", &drawn(1)).unwrap();
    keep_bytes(&piece, "screen-000002", &drawn(2)).unwrap();
    let mut source = json!({"snippets": []});
    let before = source.clone();
    attach(&mut source, &piece, &json!({"units": []}));
    assert_eq!(source, before, "no additions: the record is not touched");
    attach(&mut source, &piece, &json!({"screen_additions": [addition("screen-000002", 5.0), addition("screen-000002", 5.0)]}));
    let frames = source[FRAMES_KEY].as_object().unwrap();
    assert_eq!(frames.keys().collect::<Vec<_>>(), vec!["screen-000002"]);
    let uri = frames["screen-000002"].as_str().unwrap();
    assert!(uri.starts_with("data:image/jpeg;base64,"));
    assert_eq!(uri, format!("data:image/jpeg;base64,{}", crate::renderer::base64(&drawn(2))));
    // A frame that went bad on disk is not carried.
    std::fs::write(piece.join(DIR).join("screen-000002.jpg"), b"<script>").unwrap();
    let mut again = json!({"snippets": []});
    attach(&mut again, &piece, &json!({"screen_additions": [addition("screen-000002", 5.0)]}));
    assert_eq!(again, before);
    std::fs::remove_dir_all(piece).unwrap();
}

#[test]
fn the_frames_of_the_kept_additions_are_saved_and_every_other_frame_is_deleted() {
    let piece = folder();
    let parent = folder();
    let temp = ScreenTemp::create(&parent).unwrap();
    let mut paths = BTreeMap::new();
    for (id, seed) in [("screen-000001", 1), ("screen-000002", 2), ("screen-000003", 3)] {
        let path = temp.path().join(format!("{id}.jpg"));
        std::fs::write(&path, drawn(seed)).unwrap();
        paths.insert(id.to_string(), path);
    }
    std::fs::write(temp.path().join("sheet-0.jpg"), drawn(9)).unwrap();
    let held = HeldFrames::new(temp, paths);
    // The storyboard sheet is gone as soon as the frames are held.
    assert!(!held.folder().join("sheet-0.jpg").exists());
    let held_folder = held.folder().to_path_buf();
    assert!(held_folder.join("screen-000003.jpg").exists());
    let kept = futures_lite_block(keep(Frames { held: Some(held), fetch: None }, &piece, &[addition("screen-000001", 4.0), addition("screen-000003", 9.0)], None));
    assert_eq!(kept.saved, ["screen-000001", "screen-000003"].map(String::from).into_iter().collect());
    assert!(kept.without_picture.is_empty() && kept.cut_again.is_empty());
    assert_eq!(files(&piece), vec!["screen-000001.jpg", "screen-000003.jpg"]);
    assert!(!held_folder.exists(), "every held frame is deleted when the kept ones are saved");
    assert!(std::fs::read_dir(&parent).unwrap().next().is_none(), "nothing is left in the temporary parent");
    std::fs::remove_dir_all(piece).unwrap();
    std::fs::remove_dir_all(parent).unwrap();
}

/// Runs a future to its end on a small runtime of its own (the store is async only for the cut).
fn futures_lite_block<T>(future: impl std::future::Future<Output = T>) -> T {
    tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(future)
}

#[test]
fn no_addition_means_no_frame_is_kept_and_no_frame_is_left() {
    let piece = folder();
    let parent = folder();
    let temp = ScreenTemp::create(&parent).unwrap();
    let path = temp.path().join("screen-000001.jpg");
    std::fs::write(&path, drawn(1)).unwrap();
    keep_bytes(&piece, "screen-000009", &drawn(9)).unwrap(); // a stale file of an earlier run
    let held = HeldFrames::new(temp, BTreeMap::from([("screen-000001".to_string(), path)]));
    let kept = futures_lite_block(keep(Frames { held: Some(held), fetch: None }, &piece, &[], None));
    assert_eq!(kept, Kept::default());
    assert!(!piece.join(DIR).exists(), "the folder of frames is gone when nothing is cited");
    assert!(std::fs::read_dir(&parent).unwrap().next().is_none());
    std::fs::remove_dir_all(piece).unwrap();
    std::fs::remove_dir_all(parent).unwrap();
}

#[test]
fn a_frame_that_cannot_be_kept_leaves_its_addition_without_a_picture() {
    let piece = folder();
    let parent = folder();
    let temp = ScreenTemp::create(&parent).unwrap();
    let path = temp.path().join("screen-000001.jpg");
    std::fs::write(&path, b"this is not a picture").unwrap();
    let held = HeldFrames::new(temp, BTreeMap::from([("screen-000001".to_string(), path)]));
    let kept = futures_lite_block(keep(Frames { held: Some(held), fetch: None }, &piece, &[addition("screen-000001", 4.0)], None));
    assert!(kept.saved.is_empty());
    assert_eq!(kept.without_picture, ["screen-000001".to_string()].into_iter().collect());
    assert!(!piece.join(DIR).exists());
    std::fs::remove_dir_all(piece).unwrap();
    std::fs::remove_dir_all(parent).unwrap();
}

fn fetch_with(tools: FakeTools, parent: &Path) -> Fetch {
    Fetch {
        tools: Arc::new(move || Ok(Arc::new(tools.clone()) as Arc<dyn ScreenTools>)),
        video_id: "L_Guz73e6fw".into(),
        temp_parent: parent.to_path_buf(),
    }
}

#[test]
fn with_no_frame_held_only_the_seconds_of_the_kept_additions_are_cut_again() {
    let piece = folder();
    let parent = folder();
    let tools = FakeTools::slides(2);
    let kept = futures_lite_block(keep(
        Frames { held: None, fetch: Some(fetch_with(tools.clone(), &parent)) },
        &piece,
        &[addition("screen-000002", 150.0), addition("screen-000002", 150.0), addition("screen-000005", 420.0)],
        None,
    ));
    assert_eq!(kept.saved.len(), 2);
    assert_eq!(kept.cut_again, vec![150.0, 420.0]);
    assert_eq!(*tools.calls.fetched_seconds.lock().unwrap(), vec![vec![150.0, 420.0]], "one cut, of those seconds only");
    assert_eq!(tools.calls.looks.load(std::sync::atomic::Ordering::SeqCst), 0, "no storyboard look");
    assert_eq!(files(&piece), vec!["screen-000002.jpg", "screen-000005.jpg"]);
    assert!(std::fs::read_dir(&parent).unwrap().next().is_none(), "the temporary folder of the cut is gone");
    std::fs::remove_dir_all(piece).unwrap();
    std::fs::remove_dir_all(parent).unwrap();
}

#[test]
fn a_frame_that_is_already_in_the_piece_is_not_cut_again() {
    let piece = folder();
    let parent = folder();
    keep_bytes(&piece, "screen-000002", &drawn(2)).unwrap();
    let tools = FakeTools::slides(2);
    let kept = futures_lite_block(keep(Frames { held: None, fetch: Some(fetch_with(tools.clone(), &parent)) }, &piece, &[addition("screen-000002", 150.0)], None));
    assert_eq!(kept.saved.len(), 1);
    assert_eq!(tools.calls.total(), 0, "no tool was asked");
    std::fs::remove_dir_all(piece).unwrap();
    std::fs::remove_dir_all(parent).unwrap();
}

#[test]
fn when_the_cut_fails_the_addition_stays_without_a_picture() {
    let piece = folder();
    let parent = folder();
    let failing = FakeTools::slides(2).framing(|_| Err(FetchError::InvalidMoment));
    let kept = futures_lite_block(keep(Frames { held: None, fetch: Some(fetch_with(failing, &parent)) }, &piece, &[addition("screen-000002", 150.0)], None));
    assert!(kept.saved.is_empty());
    assert_eq!(kept.without_picture.len(), 1);
    // And with no tools at all.
    let none = Fetch { tools: Arc::new(|| Err(FetchError::YtdlpMissing)), video_id: "L_Guz73e6fw".into(), temp_parent: parent.clone() };
    let kept = futures_lite_block(keep(Frames { held: None, fetch: Some(none) }, &piece, &[addition("screen-000002", 150.0)], None));
    assert_eq!(kept.without_picture.len(), 1);
    let kept = futures_lite_block(keep(Frames::default(), &piece, &[addition("screen-000002", 150.0)], None));
    assert_eq!(kept.without_picture.len(), 1);
    assert!(!piece.join(DIR).exists());
    assert!(std::fs::read_dir(&parent).unwrap().next().is_none());
    std::fs::remove_dir_all(piece).unwrap();
    std::fs::remove_dir_all(parent).unwrap();
}

#[test]
fn a_piece_keeps_at_most_the_named_number_of_frames() {
    let piece = folder();
    let parent = folder();
    let additions: Vec<Value> = (1..=MAX_KEPT_FRAMES + 5).map(|number| addition(&format!("screen-{number:06}"), number as f64)).collect();
    let kept = futures_lite_block(keep(Frames { held: None, fetch: Some(fetch_with(FakeTools::slides(2), &parent)) }, &piece, &additions, None));
    assert_eq!(kept.saved.len(), MAX_KEPT_FRAMES);
    assert_eq!(files(&piece).len(), MAX_KEPT_FRAMES);
    std::fs::remove_dir_all(piece).unwrap();
    std::fs::remove_dir_all(parent).unwrap();
}

#[test]
fn the_guard_deletes_the_frames_unless_the_piece_was_published() {
    let piece = folder();
    keep_bytes(&piece, "screen-000001", &drawn(1)).unwrap();
    drop(Guard::new(&piece));
    assert!(!piece.join(DIR).exists(), "a failure, a cancel or a panic leaves no frame");
    keep_bytes(&piece, "screen-000001", &drawn(1)).unwrap();
    Guard::new(&piece).disarm();
    assert_eq!(files(&piece), vec!["screen-000001.jpg"]);
    let panicked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _guard = Guard::new(&piece);
        panic!("a stage went wrong");
    }));
    assert!(panicked.is_err());
    assert!(!piece.join(DIR).exists(), "a panic deletes them too");
    std::fs::remove_dir_all(piece).unwrap();
}

/// The cut of the frames that are missing is part of the job: a cancel is heard while the tool works (the tool
/// is told to stop), and before it starts (no tool is asked); nothing is kept and no folder is left.
#[tokio::test(flavor = "multi_thread")]
async fn a_cancel_stops_the_cut_that_is_running_and_the_one_not_yet_started() {
    use std::sync::atomic::{AtomicBool, Ordering};
    let piece = folder();
    let parent = folder();
    // While the tool works: the owner presses cancel; the tool waits to be told and notes that it was.
    let pressed = Arc::new(AtomicBool::new(false));
    let told = Arc::new(AtomicBool::new(false));
    let (press, note) = (pressed.clone(), told.clone());
    let tools = FakeTools::slides(2).in_frames(move |flag| {
        press.store(true, Ordering::SeqCst);
        let started = std::time::Instant::now();
        while !flag.load(Ordering::SeqCst) && started.elapsed() < std::time::Duration::from_secs(10) {
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        note.store(flag.load(Ordering::SeqCst), Ordering::SeqCst);
    });
    let watching = pressed.clone();
    let cancelled: Cancelled = Arc::new(move || watching.load(Ordering::SeqCst));
    let kept = keep(Frames { held: None, fetch: Some(fetch_with(tools.clone(), &parent)) }, &piece, &[addition("screen-000002", 150.0)], Some(&cancelled)).await;
    assert!(told.load(Ordering::SeqCst), "the tool was told to stop");
    assert!(kept.saved.is_empty() && kept.without_picture.len() == 1 && kept.cut_again.is_empty(), "{kept:?}");
    assert!(!piece.join(DIR).exists(), "no frame is kept");
    assert!(std::fs::read_dir(&parent).unwrap().next().is_none(), "the temporary folder of the cut is gone");

    // Already cancelled when the cut would start: no tool is asked.
    let tools = FakeTools::slides(2);
    let kept = keep(Frames { held: None, fetch: Some(fetch_with(tools.clone(), &parent)) }, &piece, &[addition("screen-000002", 150.0)], Some(&cancelled)).await;
    assert_eq!(tools.calls.total(), 0);
    assert_eq!(kept.without_picture.len(), 1);
    assert!(std::fs::read_dir(&parent).unwrap().next().is_none());

    // Not cancelled: the cut goes on as before, and the watch does not stay behind.
    let calm: Cancelled = Arc::new(|| false);
    let tools = FakeTools::slides(2);
    let kept = keep(Frames { held: None, fetch: Some(fetch_with(tools.clone(), &parent)) }, &piece, &[addition("screen-000002", 150.0)], Some(&calm)).await;
    assert_eq!(kept.saved.len(), 1);
    std::fs::remove_dir_all(piece).unwrap();
    std::fs::remove_dir_all(parent).unwrap();
}