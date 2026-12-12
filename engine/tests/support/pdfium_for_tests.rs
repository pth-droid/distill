//! Where the tests find `pdfium.dll` (change `local-sources-r2`): the file named by `DISTILL_PDFIUM`, else the copy in
//! `tools/pdfium/` of the repository (not committed; see `tools/pdfium/pinned.json` for the pinned release and its
//! hashes). A test that needs PDFium stops with this message when there is none.
#![allow(dead_code)]

use std::path::PathBuf;

pub fn dll() -> PathBuf {
    if let Some(path) = std::env::var_os("DISTILL_PDFIUM") {
        let path = PathBuf::from(path);
        assert!(path.is_file(), "DISTILL_PDFIUM names a file that is not there: {}", path.display());
        return path;
    }
    let copy = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..").join("tools").join("pdfium").join("pdfium.dll");
    assert!(
        copy.is_file(),
        "These tests need pdfium.dll: set DISTILL_PDFIUM to its path, or put it in tools/pdfium/ (see tools/pdfium/pinned.json)"
    );
    copy
}
