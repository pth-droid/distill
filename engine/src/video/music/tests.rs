use std::path::PathBuf;

use super::*;

struct Folder(PathBuf);

impl Folder {
    fn new() -> Self {
        let mut bytes = [0u8; 6];
        getrandom::getrandom(&mut bytes).unwrap();
        let random: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
        Self(std::env::temp_dir().join(format!("distill music 'Tiếng Việt' {random}")))
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn the_kind_of_a_file_is_told_by_its_first_bytes() {
    let cases: [(&[u8], Option<&str>); 9] = [
        (b"ID3\x04\x00\x00rest", Some("mp3")),
        (&[0xFF, 0xFB, 0x90, 0x00], Some("mp3")),
        (b"RIFF\x00\x00\x00\x00WAVEfmt ", Some("wav")),
        (b"OggS\x00\x02", Some("ogg")),
        (b"fLaC\x00\x00", Some("flac")),
        (b"\x00\x00\x00\x20ftypM4A ", Some("m4a")),
        // AAC without a container, a page, nothing.
        (&[0xFF, 0xF1, 0x50, 0x80], None),
        (b"<html>", None),
        (b"", None),
    ];
    for (bytes, kind) in cases {
        assert_eq!(ending(bytes), kind, "{bytes:?}");
    }
}

#[test]
fn a_persons_file_takes_the_place_of_the_one_before() {
    let folder = Folder::new();
    assert_eq!(list_in(&folder.0)["own"], Value::Null);
    assert_eq!(chosen_in(&folder.0, OWN).err().unwrap().code, "music_missing");

    keep_in(&folder.0, "C:\\Nhạc của tôi\\Bài 'một'.mp3", b"ID3 first").unwrap();
    assert_eq!(list_in(&folder.0)["own"], json!({"name": "Bài 'một'.mp3"}));
    keep_in(&folder.0, "two.mp3", b"RIFF\x00\x00\x00\x00WAVE second").unwrap();
    let chosen = chosen_in(&folder.0, OWN).unwrap();
    assert_eq!((chosen.name.as_str(), chosen.credit), ("two.mp3", None));
    // Named for what is in it, and read as that and nothing else.
    let (path, reader) = chosen.file(&folder.0).unwrap();
    assert_eq!((path, reader), (folder.0.join("own.wav"), "wav"));
    assert!(!folder.0.join("own.mp3").exists());

    // A file that is not audio changes nothing.
    assert_eq!(keep_in(&folder.0, "page.mp3", b"<html>").unwrap_err().code, "music_bad");
    assert_eq!(list_in(&folder.0)["own"], json!({"name": "two.mp3"}));
}

#[test]
fn the_tracks_of_the_app_have_their_ids_and_are_mp3() {
    assert!(known(OWN) && known("carefree") && !known("") && !known("../own") && !known("Carefree"));
    for track in TRACKS {
        assert_eq!(ending(track.bytes), Some("mp3"), "{}", track.id);
        let chosen = chosen_in(Path::new("nowhere"), track.id).unwrap();
        assert_eq!(chosen.saved(), json!({"id": track.id, "name": track.name, "credit": track.credit.map(|credit| credit.full)}));
        // Every track of today asks for its author: the end card names him, and the full words name the track.
        let credit = track.credit.unwrap();
        assert!(credit.short.contains("Kevin MacLeod") && credit.short.contains("CC BY 4.0"), "{}", track.id);
        assert!(credit.full.starts_with(&format!("\"{}\" Kevin MacLeod (incompetech.com)\n", track.name)), "{}", credit.full);
        assert!(credit.full.ends_with("\nhttp://creativecommons.org/licenses/by/4.0/"), "{}", credit.full);
    }
    let list = list_in(Path::new("nowhere"));
    assert_eq!(list["tracks"][0]["id"], "carefree");
    assert_eq!(list["tracks"].as_array().unwrap().len(), TRACKS.len());
}
