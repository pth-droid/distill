//! Tests of the picture store (task I1). Every picture is drawn by code or is one of the three drawings of the
//! probe (our own model output); a hostile picture is a string written here.

use std::time::{Duration, SystemTime};

use super::*;
use crate::test_pictures::{slide_jpeg, Row};

const COVER: &str = include_str!("../testdata/pictures/forest-cover.svg");
const IDEA: &str = include_str!("../testdata/pictures/forest-idea.svg");
const HOSTILE: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 720"><script>alert(1)</script><rect width="9" height="9" fill="red"/></svg>"##;

fn piece() -> PathBuf {
    let piece = std::env::temp_dir().join(format!("distill-pictures-{}", crate::random_hex(8)));
    std::fs::create_dir_all(&piece).unwrap();
    piece
}

fn jpeg(seed: u64) -> Vec<u8> {
    slide_jpeg(320, 180, seed, &[Row { figure: "42", struck_out: false }], b"")
}

fn meta() -> Meta {
    Meta {
        provider: "claude-code".into(),
        model: "sonnet".into(),
        instruction: "a green bean".into(),
        made_at: "2026-12-10T08:00:00Z".into(),
        cost: None,
    }
}

fn names(piece: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(folder(piece))
        .map(|entries| entries.flatten().map(|entry| entry.file_name().to_string_lossy().to_string()).collect())
        .unwrap_or_default();
    names.sort();
    names
}

fn lecture(ids: &[&str]) -> Value {
    let slides: Vec<Value> = ids
        .iter()
        .map(|id| json!({"layout": "picture", "title": "T", "points": ["A"], "unit_ids": ["u"], "picture": id}))
        .collect();
    json!({"parts": [{"chapter_id": "overview", "slides": slides}]})
}

/// A file that looks `age` old.
fn age(path: &Path, age: Duration) {
    let file = std::fs::OpenOptions::new().write(true).open(path).unwrap();
    file.set_modified(SystemTime::now() - age).unwrap();
}

#[test]
fn an_illustration_and_a_realistic_picture_are_kept_with_a_record_each() {
    let piece = piece();
    let first = store(&piece, Style::Illustration, COVER.as_bytes(), &meta()).unwrap();
    let second = store(&piece, Style::Realistic, &jpeg(1), &Meta { cost: Some(0.04), ..meta() }).unwrap();
    assert_eq!((first.as_str(), second.as_str()), ("pic-1", "pic-2"));
    assert_eq!(names(&piece), vec!["pic-1.json", "pic-1.svg", "pic-2.jpg", "pic-2.json"]);
    assert_eq!(std::fs::read(folder(&piece).join("pic-1.svg")).unwrap(), COVER.as_bytes());
    assert_eq!(std::fs::read(folder(&piece).join("pic-2.jpg")).unwrap(), jpeg(1));
    let record = record(&piece, "pic-1").unwrap();
    assert_eq!(
        record,
        json!({"id": "pic-1", "style": "illustration", "provider": "claude-code", "model": "sonnet",
               "instruction": "a green bean", "made_at": "2026-12-10T08:00:00Z", "cost": null})
    );
    assert_eq!(super::record(&piece, "pic-2").unwrap()["cost"], 0.04);
    assert_eq!(super::record(&piece, "pic-2").unwrap()["style"], "realistic");
    // The record holds the facts of the call and none of the picture.
    let text = std::fs::read_to_string(folder(&piece).join("pic-1.json")).unwrap();
    assert!(!text.contains("<svg") && !text.contains("base64") && text.len() < 400, "{text}");
    std::fs::remove_dir_all(piece).unwrap();
}

#[test]
fn a_picture_is_loaded_as_a_data_uri_of_its_own_kind() {
    let piece = piece();
    let drawing = store(&piece, Style::Illustration, IDEA.as_bytes(), &meta()).unwrap();
    let photo = store(&piece, Style::Realistic, &jpeg(2), &meta()).unwrap();
    let loaded = load(&piece, &drawing).unwrap();
    assert_eq!(loaded.style, Style::Illustration);
    assert_eq!(loaded.uri, format!("data:image/svg+xml;base64,{}", crate::renderer::base64(IDEA.as_bytes())));
    let loaded = load(&piece, &photo).unwrap();
    assert_eq!(loaded.style, Style::Realistic);
    assert_eq!(loaded.uri, format!("data:image/jpeg;base64,{}", crate::renderer::base64(&jpeg(2))));
    assert!(loaded.uri.bytes().all(|byte| byte.is_ascii_alphanumeric() || b":;,/+=-".contains(&byte)));
    std::fs::remove_dir_all(piece).unwrap();
}

#[test]
fn a_picture_that_fails_its_check_is_never_stored() {
    let piece = piece();
    let png = b"\x89PNG\r\n\x1a\n and more".to_vec();
    let mut big = jpeg(3);
    big.splice(big.len() - 2..big.len() - 2, std::iter::repeat(0u8).take(MAX_KEPT_FRAME_BYTES));
    for (style, bytes, fault) in [
        (Style::Illustration, HOSTILE.as_bytes().to_vec(), Fault::ElementNotAllowed),
        (Style::Illustration, b"not a drawing".to_vec(), Fault::NotWellFormed),
        (Style::Illustration, Vec::new(), Fault::NotWellFormed),
        (Style::Illustration, jpeg(1), Fault::NotWellFormed),
        (Style::Illustration, vec![b' '; MAX_SVG_BYTES + 1], Fault::TooBig),
        (Style::Realistic, png, Fault::NotJpeg),
        (Style::Realistic, COVER.as_bytes().to_vec(), Fault::NotJpeg),
        (Style::Realistic, Vec::new(), Fault::NotJpeg),
        (Style::Realistic, big, Fault::TooBig),
    ] {
        assert_eq!(store(&piece, style, &bytes, &meta()), Err(StoreError::Refused(fault)), "{style:?}");
    }
    assert!(names(&piece).is_empty(), "a refused picture leaves no file: {:?}", names(&piece));
    assert!(!folder(&piece).exists(), "and no folder");
    assert_eq!(StoreError::Refused(Fault::TooBig).code(), "too_big");
    assert_eq!(StoreError::Disk.code(), "disk");
    std::fs::remove_dir_all(piece).unwrap();
}

#[test]
fn the_text_of_a_record_is_clipped_and_a_cost_is_a_plain_number() {
    let piece = piece();
    let long = "ê".repeat(5000);
    let id = store(
        &piece,
        Style::Illustration,
        IDEA.as_bytes(),
        &Meta { provider: long.clone(), model: long.clone(), instruction: long.clone(), made_at: long, cost: Some(f64::NAN) },
    )
    .unwrap();
    let record = record(&piece, &id).unwrap();
    assert_eq!(record["provider"].as_str().unwrap().chars().count(), 80);
    assert_eq!(record["model"].as_str().unwrap().chars().count(), 120);
    assert_eq!(record["instruction"].as_str().unwrap().chars().count(), 2000);
    assert_eq!(record["made_at"].as_str().unwrap().chars().count(), 40);
    assert_eq!(record["cost"], Value::Null, "a cost that is not a number is no cost");
    let id = store(&piece, Style::Illustration, IDEA.as_bytes(), &Meta { cost: Some(-1.0), ..meta() }).unwrap();
    assert_eq!(super::record(&piece, &id).unwrap()["cost"], Value::Null);
    std::fs::remove_dir_all(piece).unwrap();
}

#[test]
fn ids_do_not_repeat_even_when_pictures_are_stored_at_the_same_time() {
    let piece = piece();
    let ids: Vec<String> = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..12)
            .map(|n| {
                let piece = &piece;
                scope.spawn(move || {
                    if n % 2 == 0 {
                        store(piece, Style::Illustration, IDEA.as_bytes(), &meta()).unwrap()
                    } else {
                        store(piece, Style::Realistic, &jpeg(n), &meta()).unwrap()
                    }
                })
            })
            .collect();
        workers.into_iter().map(|worker| worker.join().unwrap()).collect()
    });
    let distinct: BTreeSet<&String> = ids.iter().collect();
    assert_eq!(distinct.len(), 12, "{ids:?}");
    for id in &ids {
        assert!(is_picture_id(id));
        assert!(load(&piece, id).is_some(), "{id} loads");
    }
    assert_eq!(names(&piece).len(), 24, "two files for each");
    std::fs::remove_dir_all(piece).unwrap();
}

#[test]
fn a_picture_that_was_stored_and_pruned_leaves_its_number_to_the_next_one_without_a_clash() {
    let piece = piece();
    let first = store(&piece, Style::Illustration, IDEA.as_bytes(), &meta()).unwrap();
    let second = store(&piece, Style::Illustration, COVER.as_bytes(), &meta()).unwrap();
    prune(&piece, &BTreeSet::from([first.clone()]), Duration::ZERO);
    let third = store(&piece, Style::Illustration, COVER.as_bytes(), &meta()).unwrap();
    assert_eq!((first.as_str(), second.as_str()), ("pic-1", "pic-2"));
    assert_ne!(third, first);
    assert!(load(&piece, &first).is_some() && load(&piece, &third).is_some());
    std::fs::remove_dir_all(piece).unwrap();
}

// ---------------------------------------------------------------------------------------------------------
// Loading checks again: a file that was planted or changed is dropped
// ---------------------------------------------------------------------------------------------------------

fn plant(piece: &Path, name: &str, bytes: &[u8]) {
    std::fs::create_dir_all(folder(piece)).unwrap();
    std::fs::write(folder(piece).join(name), bytes).unwrap();
}

fn plant_record(piece: &Path, id: &str, style: &str) {
    plant(piece, &format!("{id}.json"), json!({"id": id, "style": style, "provider": "x", "model": "y", "instruction": "", "made_at": "", "cost": null}).to_string().as_bytes());
}

#[test]
fn a_file_put_there_by_hand_is_checked_when_it_is_loaded() {
    let piece = piece();
    // A hostile drawing with a good record: refused when loaded.
    plant(&piece, "pic-1.svg", HOSTILE.as_bytes());
    plant_record(&piece, "pic-1", "illustration");
    assert_eq!(load(&piece, "pic-1"), None);
    // A good drawing with a good record loads, so the refusal above is the check and not the setup.
    plant(&piece, "pic-2.svg", IDEA.as_bytes());
    plant_record(&piece, "pic-2", "illustration");
    assert!(load(&piece, "pic-2").is_some());
    // A drawing without a record is not a picture of this app.
    plant(&piece, "pic-3.svg", IDEA.as_bytes());
    assert_eq!(load(&piece, "pic-3"), None);
    // A record without a file.
    plant_record(&piece, "pic-4", "illustration");
    assert_eq!(load(&piece, "pic-4"), None);
    // A record that names the other style: the file of that style is not there.
    plant(&piece, "pic-5.svg", IDEA.as_bytes());
    plant_record(&piece, "pic-5", "realistic");
    assert_eq!(load(&piece, "pic-5"), None);
    // The file of the other style is not read through the record of this one.
    plant(&piece, "pic-6.jpg", &jpeg(6));
    plant_record(&piece, "pic-6", "illustration");
    assert_eq!(load(&piece, "pic-6"), None);
    // A record of another id, a record that is not JSON, a record of an unknown style.
    plant(&piece, "pic-7.svg", IDEA.as_bytes());
    plant_record(&piece, "pic-8", "illustration");
    std::fs::rename(folder(&piece).join("pic-8.json"), folder(&piece).join("pic-7.json")).unwrap();
    assert_eq!(load(&piece, "pic-7"), None, "the record of pic-8 does not name pic-7");
    plant(&piece, "pic-9.svg", IDEA.as_bytes());
    plant(&piece, "pic-9.json", b"{not json");
    assert_eq!(load(&piece, "pic-9"), None);
    plant(&piece, "pic-10.svg", IDEA.as_bytes());
    plant_record(&piece, "pic-10", "vector");
    assert_eq!(load(&piece, "pic-10"), None);
    // A realistic picture that is not a whole JPEG, or is too big.
    plant(&piece, "pic-11.jpg", b"<html><script>alert(1)</script></html>");
    plant_record(&piece, "pic-11", "realistic");
    assert_eq!(load(&piece, "pic-11"), None);
    let good = jpeg(7);
    plant(&piece, "pic-12.jpg", &good[..good.len() - 2]);
    plant_record(&piece, "pic-12", "realistic");
    assert_eq!(load(&piece, "pic-12"), None);
    let mut big = good.clone();
    big.splice(big.len() - 2..big.len() - 2, std::iter::repeat(0u8).take(MAX_KEPT_FRAME_BYTES));
    plant(&piece, "pic-13.jpg", &big);
    plant_record(&piece, "pic-13", "realistic");
    assert_eq!(load(&piece, "pic-13"), None);
    // An enormous file is not read whole.
    plant(&piece, "pic-14.svg", &vec![b' '; MAX_SVG_BYTES * 3]);
    plant_record(&piece, "pic-14", "illustration");
    assert_eq!(load(&piece, "pic-14"), None);
    std::fs::remove_dir_all(piece).unwrap();
}

#[test]
fn a_picture_that_is_changed_after_it_was_stored_is_dropped() {
    let piece = piece();
    let id = store(&piece, Style::Illustration, IDEA.as_bytes(), &meta()).unwrap();
    assert!(load(&piece, &id).is_some());
    std::fs::write(folder(&piece).join(format!("{id}.svg")), HOSTILE).unwrap();
    assert_eq!(load(&piece, &id), None);
    let photo = store(&piece, Style::Realistic, &jpeg(8), &meta()).unwrap();
    assert!(load(&piece, &photo).is_some());
    std::fs::write(folder(&piece).join(format!("{photo}.jpg")), IDEA).unwrap();
    assert_eq!(load(&piece, &photo), None);
    std::fs::remove_file(folder(&piece).join(format!("{photo}.jpg"))).unwrap();
    assert_eq!(load(&piece, &photo), None, "a missing file is no picture");
    std::fs::remove_dir_all(piece).unwrap();
}

#[test]
fn an_id_that_is_not_an_id_names_no_file() {
    let piece = piece();
    store(&piece, Style::Illustration, IDEA.as_bytes(), &meta()).unwrap();
    // A file outside the folder of pictures that an id could try to reach.
    plant(&piece, "pic-1.svg", IDEA.as_bytes());
    std::fs::write(piece.join("outside.svg"), IDEA).unwrap();
    std::fs::write(piece.join("outside.json"), json!({"id": "../outside", "style": "illustration"}).to_string()).unwrap();
    for bad in ["", "pic-", "../outside", "..\\outside", "pic-1/../../outside", "pic-1.svg", "pic-1.json", "PIC-1", "pic-0001x", "C:\\x", "pic-1\0", "/pic-1"] {
        assert_eq!(load(&piece, bad), None, "{bad:?}");
        assert_eq!(record(&piece, bad), None, "{bad:?}");
    }
    assert!(load(&piece, "pic-1").is_some());
    std::fs::remove_dir_all(piece).unwrap();
}

// ---------------------------------------------------------------------------------------------------------
// Attach: the pictures the page needs
// ---------------------------------------------------------------------------------------------------------

#[test]
fn only_the_pictures_a_slide_names_and_that_load_go_to_the_page() {
    let piece = piece();
    let drawing = store(&piece, Style::Illustration, IDEA.as_bytes(), &meta()).unwrap();
    let photo = store(&piece, Style::Realistic, &jpeg(9), &meta()).unwrap();
    store(&piece, Style::Illustration, COVER.as_bytes(), &meta()).unwrap();
    plant(&piece, "pic-9.svg", HOSTILE.as_bytes());
    plant_record(&piece, "pic-9", "illustration");
    let mut source = json!({"title": "S"});
    attach(&mut source, &piece, &lecture(&[&drawing, &photo, "pic-9", "pic-77"]));
    let carried = source[PICTURES_KEY].as_object().unwrap();
    assert_eq!(carried.keys().collect::<Vec<_>>(), vec![&drawing, &photo], "not the unnamed one, not the hostile, not the missing");
    assert_eq!(carried[&drawing]["style"], "illustration");
    assert!(carried[&drawing]["uri"].as_str().unwrap().starts_with("data:image/svg+xml;base64,"));
    assert!(carried[&photo]["uri"].as_str().unwrap().starts_with("data:image/jpeg;base64,"));
    assert_eq!(source["title"], "S");
    // Nothing is put on the source of a deck that names no usable picture, so it is drawn as before.
    for lecture in [lecture(&[]), lecture(&["pic-77"]), lecture(&["pic-9"]), json!({}), Value::Null] {
        let mut source = json!({"title": "S"});
        attach(&mut source, &piece, &lecture);
        assert_eq!(source, json!({"title": "S"}));
    }
    let mut not_an_object = json!([1]);
    attach(&mut not_an_object, &piece, &lecture(&[&drawing]));
    assert_eq!(not_an_object, json!([1]));
    std::fs::remove_dir_all(piece).unwrap();
}

// ---------------------------------------------------------------------------------------------------------
// Prune: a picture lives while the plan or the history names it
// ---------------------------------------------------------------------------------------------------------

#[test]
fn the_ids_to_keep_are_those_of_the_plan_and_of_every_step_of_the_history() {
    let step = |ids: &[&str]| json!({"label": "x", "lecture": lecture(ids), "chapters": {}});
    let kept = named_ids(
        &lecture(&["pic-1", "pic-2"]),
        &[step(&["pic-3"]), step(&[]), step(&["pic-2", "pic-4"])],
        &[step(&["pic-5"])],
    );
    assert_eq!(kept.into_iter().collect::<Vec<_>>(), vec!["pic-1", "pic-2", "pic-3", "pic-4", "pic-5"]);
    assert!(named_ids(&lecture(&[]), &[], &[]).is_empty());
    // A step without a plan, or with a plan that names a bad id, names nothing.
    assert!(named_ids(&json!({}), &[json!({"label": "x"}), step(&["../x", "pic-"])], &[]).is_empty());
}

#[test]
fn a_picture_file_goes_when_nothing_names_it_and_not_before() {
    let piece = piece();
    let ids: Vec<String> = (0..4)
        .map(|n| store(&piece, if n % 2 == 0 { Style::Illustration } else { Style::Realistic }, &if n % 2 == 0 { IDEA.as_bytes().to_vec() } else { jpeg(n) }, &meta()).unwrap())
        .collect();
    plant(&piece, "pic-9.svg.part", b"half");
    plant(&piece, "stray.txt", b"x");
    plant(&piece, "pic-99.png", b"x");
    prune(&piece, &BTreeSet::from([ids[0].clone(), ids[3].clone()]), Duration::ZERO);
    assert_eq!(names(&piece), vec!["pic-1.json", "pic-1.svg", "pic-4.jpg", "pic-4.json"]);
    assert!(load(&piece, &ids[0]).is_some() && load(&piece, &ids[3]).is_some());
    assert_eq!(load(&piece, &ids[1]), None);
    prune(&piece, &BTreeSet::new(), Duration::ZERO);
    assert!(!folder(&piece).exists(), "the folder goes with its last picture");
    prune(&piece, &BTreeSet::new(), Duration::ZERO);
    std::fs::remove_dir_all(piece).unwrap();
}

#[test]
fn a_picture_stored_a_moment_ago_is_safe_until_a_slide_names_it() {
    let piece = piece();
    let old = store(&piece, Style::Illustration, IDEA.as_bytes(), &meta()).unwrap();
    let new = store(&piece, Style::Illustration, COVER.as_bytes(), &meta()).unwrap();
    for name in names(&piece) {
        if name.starts_with(&format!("{old}.")) {
            age(&folder(&piece).join(name), FRESH + Duration::from_secs(60));
        }
    }
    prune(&piece, &BTreeSet::new(), FRESH);
    assert_eq!(load(&piece, &old), None, "an old picture that nothing names goes");
    assert!(load(&piece, &new).is_some(), "a picture stored a moment ago stays for now");
    for name in names(&piece) {
        age(&folder(&piece).join(name), FRESH + Duration::from_secs(60));
    }
    prune(&piece, &BTreeSet::new(), FRESH);
    assert!(!folder(&piece).exists());
    std::fs::remove_dir_all(piece).unwrap();
}

#[test]
fn deleting_the_pictures_of_a_piece_removes_the_folder_and_only_that() {
    let piece = piece();
    store(&piece, Style::Illustration, IDEA.as_bytes(), &meta()).unwrap();
    std::fs::write(piece.join("lecture.json"), "{}").unwrap();
    remove_all(&piece);
    assert!(!folder(&piece).exists());
    assert!(piece.join("lecture.json").is_file());
    remove_all(&piece);
    std::fs::remove_dir_all(piece).unwrap();
}

// ---- The picture of a service (part B of change `local-sources-r2`) ----

#[test]
fn a_picture_of_a_service_is_kept_with_its_format_and_loads_as_a_data_uri_of_that_format() {
    let piece = piece();
    let png = crate::test_pictures::png(320, 256, 3);
    let big_jpeg = slide_jpeg(1536, 1024, 4, &[Row { figure: "7", struck_out: false }], b"");
    assert!(big_jpeg.len() > 0 && picture_limit_over_a_frame(&big_jpeg), "this one is bigger than a screen frame may be");
    // Either style can be a picture of a service: the style is what was asked, the format is what came back.
    let first = store_service_picture(&piece, Style::Illustration, &png, &Meta { cost: Some(0.04), ..meta() }).unwrap();
    let second = store_service_picture(&piece, Style::Realistic, &big_jpeg, &meta()).unwrap();
    let third = store_service_picture(&piece, Style::Realistic, &png, &meta()).unwrap();
    assert_eq!((first.as_str(), second.as_str(), third.as_str()), ("pic-1", "pic-2", "pic-3"));
    assert_eq!(names(&piece), ["pic-1.json", "pic-1.png", "pic-2.jpg", "pic-2.json", "pic-3.json", "pic-3.png"]);
    let record = record(&piece, &first).unwrap();
    assert_eq!((record["style"].clone(), record["format"].clone(), record["cost"].clone()), (json!("illustration"), json!("png"), json!(0.04)));
    assert_eq!(super::record(&piece, &second).unwrap()["format"], "jpg");
    let loaded = load(&piece, &first).unwrap();
    assert_eq!((loaded.style, loaded.format), (Style::Illustration, "png"));
    assert_eq!(loaded.uri, format!("data:image/png;base64,{}", crate::renderer::base64(&png)));
    let loaded = load(&piece, &second).unwrap();
    assert_eq!((loaded.style, loaded.format), (Style::Realistic, "jpg"));
    assert!(loaded.uri.starts_with("data:image/jpeg;base64,"));
    assert_eq!(load(&piece, &third).unwrap().format, "png");
    // The pictures that the old path kept have the formats that they had.
    let old = store(&piece, Style::Illustration, COVER.as_bytes(), &meta()).unwrap();
    assert_eq!(load(&piece, &old).unwrap().format, "svg");
    assert!(record_of_old_has_no_format(&piece, &old));
    // The deck gets the format with the picture.
    let mut source = json!({});
    attach(&mut source, &piece, &lecture(&[&first, &second, &old]));
    let kept = &source[PICTURES_KEY];
    assert_eq!((kept[&first]["style"].clone(), kept[&first]["format"].clone()), (json!("illustration"), json!("png")));
    assert_eq!(kept[&second]["format"], "jpg");
    assert_eq!(kept[&old]["format"], "svg");
}

fn picture_limit_over_a_frame(bytes: &[u8]) -> bool {
    bytes.len() > crate::screen_frames::MAX_KEPT_FRAME_BYTES || crate::picture_check::check_jpeg(bytes).is_err()
}

fn record_of_old_has_no_format(piece: &Path, id: &str) -> bool {
    record(piece, id).is_some_and(|record| record.get("format").is_none())
}

#[test]
fn a_picture_that_a_service_sent_and_the_check_refuses_is_never_stored() {
    let piece = piece();
    for (name, bytes, fault) in [
        ("nothing", Vec::new(), Fault::NotPicture),
        ("words", b"I cannot draw that".to_vec(), Fault::NotPicture),
        ("a drawing", COVER.as_bytes().to_vec(), Fault::NotPicture),
        ("too small", crate::test_pictures::png(100, 100, 1), Fault::TooSmall),
        ("too big", vec![0u8; crate::picture_check::MAX_SERVICE_PICTURE_BYTES + 1], Fault::TooBig),
    ] {
        assert_eq!(store_service_picture(&piece, Style::Realistic, &bytes, &meta()), Err(StoreError::Refused(fault)), "{name}");
    }
    assert!(names(&piece).is_empty(), "{:?}", names(&piece));
}

#[test]
fn a_picture_of_a_service_that_is_changed_or_swapped_after_it_was_stored_is_dropped_when_loaded() {
    let piece = piece();
    let id = store_service_picture(&piece, Style::Realistic, &crate::test_pictures::png(300, 300, 5), &meta()).unwrap();
    assert!(load(&piece, &id).is_some());
    let file = folder(&piece).join(format!("{id}.png"));
    // A file of another kind, one that is too small, one that is cut: none of them is shown.
    for replacement in [COVER.as_bytes().to_vec(), crate::test_pictures::png(64, 64, 1), crate::test_pictures::png(300, 300, 5)[..200].to_vec(), jpeg(9)] {
        std::fs::write(&file, replacement).unwrap();
        assert!(load(&piece, &id).is_none());
    }
    // A record that names a format whose file is not there, or a format that the app never writes.
    std::fs::remove_file(&file).unwrap();
    assert!(load(&piece, &id).is_none());
    let path = folder(&piece).join(format!("{id}.json"));
    let mut record: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    record["format"] = json!("gif");
    std::fs::write(&path, record.to_string()).unwrap();
    assert!(load(&piece, &id).is_none());
}
