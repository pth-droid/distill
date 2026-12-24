use super::*;

struct Folder(PathBuf);

impl Folder {
    fn new() -> Self {
        let folder = std::env::temp_dir().join(format!("distill-original-{}", crate::random_hex(8)));
        fs::create_dir_all(folder.join("job")).unwrap();
        Self(folder)
    }

    fn job(&self) -> PathBuf {
        self.0.join("job")
    }

    /// A chosen file of this size, as the engine records it.
    fn chosen(&self, size: u64) -> (PathBuf, Value) {
        let path = self.0.join("own.pdf");
        fs::File::create(&path).unwrap().set_len(size).unwrap();
        let place = local_files::record(&local_files::Chosen::of(path.clone()).unwrap());
        (path, place)
    }

    fn names(&self) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(self.job()).unwrap().map(|entry| entry.unwrap().file_name().into_string().unwrap()).collect();
        names.sort();
        names
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// D1 = A: up to 50 MB a copy; over it the location of a chosen file, and nothing of an upload.
#[test]
fn a_file_over_the_limit_is_not_copied() {
    assert_eq!(LIMIT, 52_428_800);
    let folder = Folder::new();
    let (path, place) = folder.chosen(LIMIT);
    keep(&folder.job(), "own.pdf", Origin::Place(place));
    assert_eq!(fs::metadata(folder.job().join(COPY)).unwrap().len(), LIMIT);
    assert_eq!(find(&folder.job()), Found::File(folder.job().join(COPY)));
    let (_, place) = folder.chosen(LIMIT + 1);
    keep(&folder.job(), "own.pdf", Origin::Place(place));
    assert_eq!(folder.names(), [RECORD], "the older copy is gone and no new one is made");
    assert_eq!(find(&folder.job()), Found::File(path.clone()));
    fs::write(&path, b"other").unwrap();
    assert_eq!(find(&folder.job()), Found::Changed);
    fs::remove_file(&path).unwrap();
    assert_eq!(find(&folder.job()), Found::Gone);
    keep(&folder.job(), "own.pdf", Origin::Upload(&vec![0; LIMIT as usize + 1]));
    assert_eq!((folder.names(), find(&folder.job())), (vec![RECORD.to_string()], Found::TooLarge));
    assert!(!fs::read_to_string(folder.job().join(RECORD)).unwrap().contains("place"));
}

/// A chosen file that changed after the choice is not the original of the text: no copy, whole or in part.
#[test]
fn a_changed_file_is_not_copied() {
    let folder = Folder::new();
    let (path, place) = folder.chosen(10);
    fs::write(&path, b"another file").unwrap();
    keep(&folder.job(), "own.pdf", Origin::Place(place));
    assert_eq!((folder.names(), find(&folder.job())), (vec![RECORD.to_string()], Found::Changed));
}

/// Forgotten: a copy, and one that a stopped engine did not finish. A retry has the copy again from the chosen file; of an
/// upload nothing is left.
#[test]
fn a_forgotten_copy_comes_back_from_the_chosen_file_only() {
    let folder = Folder::new();
    let (_, place) = folder.chosen(10);
    keep(&folder.job(), "own.pdf", Origin::Place(place));
    fs::write(folder.job().join(WRITING), b"half").unwrap();
    forget(&folder.job());
    assert_eq!(folder.names(), [RECORD]);
    restore(&folder.job());
    assert_eq!(folder.names(), [RECORD, COPY]);
    keep(&folder.job(), "own.pdf", Origin::Upload(b"%PDF-"));
    assert_eq!(folder.names(), [RECORD, COPY]);
    forget(&folder.job());
    restore(&folder.job());
    assert_eq!((folder.names(), find(&folder.job())), (Vec::new(), Found::NotKept));
    keep(&folder.job(), "own.pdf", Origin::Upload(b"%PDF-"));
    forget_all(&folder.job());
    assert_eq!(folder.names(), Vec::<String>::new());
}

#[test]
fn only_ids_of_passages_are_taken() {
    assert_eq!(wanted_ids("s000001,s000002.p001"), Some(vec!["s000001".into(), "s000002.p001".into()]));
    for other in ["", "s", "s1,", "s1 s2", "..", "s000001.p1", "s000001/..", "S000001", "s0000000001", "sé"] {
        assert_eq!(wanted_ids(other), None, "{other}");
    }
}
