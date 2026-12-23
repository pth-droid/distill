//! The release copy of a piece (change `editor-finishing`, M4): what leaves the app without the marks of the work on it.
//!
//! It is drawn from the saved records at the moment of the export and is not kept. Two things are left out and nothing
//! else (owner decisions H1 and H2): the foot mark "Added by the presenter" of a deck, and the review notes. Review notes
//! are the caveats of the source review ("Source review: ...") on ideas and connections, the line of a screen slide's
//! notes about the software that read its text, and the label "Overview needs source review" of a page. The sentence
//! about added slides on the limits slide, the status badges, the limitations and every other caveat stay: they tell
//! the reader how far to trust the piece.
//!
//! What makes a caveat a review note is in `note_labels::is_review_note`.

use std::path::Path;

use serde_json::Value;

use crate::note_labels::{is_review_note, page_records};
use crate::{renderer, share};

/// The reader's line that puts the label over the caveats of an uncertain overview, and the same without the label.
/// With no caveat left there is nothing to show, so there is no empty box.
const LABELLED: &str = "if(knowledge.main_conclusion_status==='uncertain'){const note=el('div','caveat');note.append(el('strong','',t('Overview needs source review','Cần kiểm tra toàn cảnh với nguồn')));";
const UNLABELLED: &str = "if(knowledge.main_conclusion_status==='uncertain'&&(knowledge.main_conclusion_caveats||[]).length){const note=el('div','caveat');";

pub fn reader_script(script: &str) -> String {
    script.replacen(LABELLED, UNLABELLED, 1)
}

fn drop_notes(item: &mut Value, list: &str, status: &str) {
    let status = item.get(status).and_then(Value::as_str).map(str::to_string);
    if let Some(notes) = item.get_mut(list).and_then(Value::as_array_mut) {
        notes.retain(|note| !note.as_str().is_some_and(|note| is_review_note(note, status.as_deref())));
    }
}

/// The knowledge model without the review notes of its ideas and connections: what a deck's notes are drawn from.
pub fn without_idea_notes(knowledge: &Value) -> Value {
    let mut out = knowledge.clone();
    for field in ["units", "relationships"] {
        for item in out.get_mut(field).and_then(Value::as_array_mut).into_iter().flatten() {
            drop_notes(item, "caveats", "status");
        }
    }
    out
}

/// The same for a page, where a review note can also stand with the overview.
pub fn without_review_notes(knowledge: &Value) -> Value {
    let mut out = without_idea_notes(knowledge);
    drop_notes(&mut out, "main_conclusion_caveats", "main_conclusion_status");
    out
}

/// The release copy of a saved piece, in the look it has now. Nothing is written.
pub fn of_piece(root: &Path, generation: &Value) -> Result<String, String> {
    let file = share::deck_path(root, generation)?;
    let folder = file.parent().ok_or("The saved page folder is missing.")?;
    if generation["metadata"]["output_format"] == "lecture" {
        let (source, knowledge, lecture, figures) = share::deck_records(folder)?;
        renderer::lecture_page_for_release(&source, &knowledge, &lecture, figures.as_ref(), &share::deck_look(generation, &file))
    } else {
        let (source, knowledge, presentation, figures) = page_records(folder)?;
        renderer::study_page_for_release(&source, &knowledge, &presentation, figures.as_ref())
    }
}
