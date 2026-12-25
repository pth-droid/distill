//! The words for a document (change `paper-profile`, T3): a document has passages, authors, sections and pages; it has no
//! speaker, no transcript and no time marks. The instructions of the AI and the script of the page are written for a talk;
//! here they are put in the words of a document. Every other source keeps its words byte for byte: nothing here is called
//! for it.

/// Sentences of the instructions that speak of a talk, each with what is said about a document. Whole sentences come first,
/// single words after them. A test holds each one against the instructions: a sentence that changes there must change here.
const INSTRUCTIONS: [(&str, &str); 27] = [
    ("Convert timestamped transcripts and dense source text into", "Convert papers, reports, theses and other documents into"),
    ("[transcript-analysis](references/transcript-analysis.md)", "the guidance for reading a document"),
    ("chronology, and speaker identity only when supplied.", "chronology, and the attribution to the authors or to the works they cite."),
    ("A speaker's assertion is not an externally verified fact.", "What the authors state is not an externally verified fact."),
    ("Preserve the speaker's attribution and qualifiers.", "Preserve the authors' attribution and qualifiers."),
    ("with no borrowed transcript citation", "with no borrowed citation of the document"),
    ("Do not invent a timestamp, page, speaker, number,", "Do not invent a section, page, author, number,"),
    ("Source snippets can overlap; their caption display duration is not exact speech duration.", "Source passages can overlap."),
    ("rather than attributed to the speaker", "rather than attributed to the authors"),
    ("declare the speaker's claim verified", "declare the authors' claim verified"),
    ("# Transcript analysis", "# Reading a document"),
    ("the speaker's claimed mechanism", "the mechanism that the authors claim"),
    ("A long conversation can hold few ideas; a short dense lecture can hold many.", "A long section can hold few ideas; a short dense one can hold many."),
    ("how casually it is spoken", "how plainly it is written"),
    ("A timeline uses real source sections and timestamps; imported untimed text uses source order instead.", "A timeline uses the real sections of the document in their order."),
    ("a key passage worth hearing in the speaker's own words", "a key passage worth reading in the authors' own words"),
    ("never as the speaker's verified claim", "never as a verified claim of the authors"),
    ("as the speaker's claim", "as a claim of the authors"),
    ("never by its length or speaking style", "never by its length or its style"),
    ("rather than disconnected caption fragments", "rather than disconnected fragments"),
    (
        "Timing is preserved separately; do not claim source timestamps are absent because these semantic inputs omit them.",
        "The app itself keeps the section and the page of each passage: do not claim that they are absent. In a text for the reader never write a passage ID or a field name; say in words what the authors write.",
    ),
    ("Preserve uncertainty and speaker attribution.", "Preserve uncertainty and the attribution to the authors."),
    ("every topic in the transcript was retained", "every topic in the document was retained"),
    ("Reasons and limitations use the same language", "Reasons and limitations are read by a person: name a passage by what it says, never by its ID, and never write a field name. They use the same language"),
    ("Reasons use the conclusion's language.", "Reasons use the conclusion's language; a person reads them, so never write a passage ID or a field name in them."),
    ("source snippet", "source passage"),
    ("snippet ID", "passage ID"),
];

/// The instructions of a request for a document.
pub fn instructions(text: &str) -> String {
    INSTRUCTIONS.iter().fold(text.to_string(), |text, (talk, document)| text.replace(talk, document))
}

/// What every stage of a document is told. A paper is read in parts, so "not stated" is never known in one request; and the
/// reader of a PDF keeps U+FFFD where the font of the file does not say which sign is printed ("≥4" was once read as "4").
const TRUST: &str = "# Rules for a document

- The sign U+FFFD (\u{FFFD}) stands for a printed sign that could not be read. Never guess it, and never leave it out of a quote. When it stands before a number, say in the text that the sign before this number could not be read; do not give the bare number, and do not write \"at least\", \"less than\" or \"about\" for it.
- Copy each number with its sign, its unit, its power of ten and the word or sign that limits it (≥, <, \"about\", \"up to\"). Do not round and do not calculate. Add no such word where the document has none.
- You see a part of the document. Never say that the document lacks something: another part can have it. Leave out what you do not see.
- A reader sees every text, caveat and limitation. Never write about your input: no \"the passages provided\", \"the supplied excerpt\", \"the given text\" in any wording. A curve that is only drawn may be named so: \"only in Figure 1\".";

/// What the steps are told that write, join and review ideas and the digest: each line is about a text that was true word for
/// word, or nearly so, and that a reader took wrongly.
const MISLEADING: &str = "
- When the document says, or shows with a p value or equal letters in a table, that a difference is not significant, say so first; the values may follow. Never call them higher, lower or rising, and do not call them equal.
- Every note, caveat, limitation and reason: a person reads it, not a writer. Give the fact of the document that this reader needs (\"The 38 kg are of day 28, the curve is of day 91\"), never an order (\"cite …\", \"cần nêu …\", \"nên ghi …\") or a remark on this text, its summary or its quotes.
- Call your own conclusion an inference, but never write that the authors do not say it: another part can.
- A note that the document contradicts itself names both places and what each says, of the same quantity, group and analysis. Two analyses with two results are no contradiction.
- Parts that do not add up to the whole are \"among them\" (\"trong đó có\"), not \"consists of\" (\"gồm\"). A total of two things is called so (\"tổng cộng\").
- A fact of a cited work inside an idea about this study names that work in its sentence (\"theo Holm và cộng sự\").";

/// The guidance of a stage for a document: in its words, with the rules of trust.
pub fn stage_instructions(stage: &str, guidance: &str) -> String {
    let guidance = instructions(guidance);
    let rules = if ["extraction", "synthesis", "grounding", "digest"].contains(&stage) { format!("{TRUST}{MISLEADING}") } else { TRUST.to_string() };
    if guidance.is_empty() { rules } else { format!("{guidance}\n\n{rules}") }
}

/// The line of reader.js that names the origin of a transcript.
const ORIGIN: &str = "    const origins={generated_captions:t('Automatic captions','Phụ đề tự động'),manual_captions:t('Publisher captions','Phụ đề của tác giả'),groq:t('Audio transcription','Chép lời từ âm thanh'),import:t('Imported text','Văn bản đã nhập')};\n";

/// The words and the marks of a talk in the script of the page, each with what the page of a document has there.
const SCRIPT: [(&str, &str); 20] = [
    // A language that nobody named is not worth a line.
    (
        "    meta.append(el('span','',t('Source language: '",
        "    if(!/^(unknown)?$/i.test(String(source.language??'').trim()))meta.append(el('span','',t('Source language: '",
    ),
    (ORIGIN, ""),
    ("t('Transcript: ','Bản chép lời: ')+(origins[source.origin]||t('Saved source','Nguồn đã lưu'))", "t('Document: ','Tài liệu: ')+doc.kind"),
    ("t('Read source at ','Đọc nguồn tại ')+label", "t('Read the passage: ','Đọc đoạn gốc: ')+placeOf(e.snippet_ids)"),
    ("videoLink(start,t('Open source','Mở nguồn'))", "placeMark(s.snippet_ids)"),
    ("The transcript is not evidence for this statement.", "The document is not evidence for this statement."),
    ("Bản chép lời không phải bằng chứng cho thông tin này.", "Tài liệu không phải bằng chứng cho thông tin này."),
    ("start===undefined?t('Untimed source','Nguồn không có mốc'):time(start)+(end!==undefined?`–${time(end)}`:'')", "placeOf(e.snippet_ids)"),
    ("t('Show in transcript','Xem trong bản chép lời')", "t('Show in the full text','Xem trong tài liệu gốc')"),
    ("This idea refers to a demonstration or visual that the transcript does not fully describe. Check the original video.", "This idea refers to a figure, a table or a formula that the text does not fully describe. Check the original document."),
    ("Ý tưởng này liên quan đến hình ảnh hoặc thao tác mà bản chép lời chưa mô tả đầy đủ. Cần xem video gốc.", "Ý tưởng này liên quan đến hình, bảng hoặc công thức mà phần chữ chưa mô tả đầy đủ. Cần xem tài liệu gốc."),
    ("specialist chapters keep their details; conversation stays short.", "specialist chapters keep their details; simple ones stay short."),
    ("chương chuyên sâu giữ chi tiết, đoạn trò chuyện được rút gọn.", "chương chuyên sâu giữ chi tiết, chương đơn giản được rút gọn."),
    ("head.append(videoLink(start,start===undefined?t(`Chapter ${i+1}`,`Chương ${i+1}`):time(start)),", "head.append(el('span','source-link',chapterPlace(c)),"),
    ("t('Untimed','Không có mốc')", "''"),
    ("banter:t('conversation','trò chuyện')", "banter:t('aside','ngoài lề')"),
    // The place of a quote carries its passages, the quotes of an idea stand under it, and the chapters become the stops of the
    // route (reader-document.js).
    ("box.append(videoLink(start,caption),", "box.append(placeMark(e.snippet_ids,caption),"),
    ("item.append(head,citedText('p','note-summary',u.summary,u));", "item.append(head,citedText('p','note-summary',u.summary,u),quotesOf(u));"),
    ("'note-idea-title'),citedText('p','note-summary',u.summary,u));", "'note-idea-title'),citedText('p','note-summary',u.summary,u),quotesOf(u));"),
    ("article.append(ideas);list.append(article);});}", "article.append(ideas);list.append(article);});drawStops(list);}"),
];
/// The last step before the page of a document is drawn, after the editor or the left-out parts have taken their place: quotes of one
/// place stand together (reader-document.js).
pub const JOIN: &str = "  {const draw=evidenceBlock;evidenceBlock=(item,targetId)=>joinPlaces(draw(item,targetId),item);}\n";

/// The same for the script of the editor of the page.
const EDIT_SCRIPT: [(&str, &str); 3] = [
    ("transcript:['transcript','bản chép lời']", "transcript:['full text','tài liệu gốc']"),
    ("t('The words of a hidden quote are also left out of the transcript.','Lời của trích dẫn đang ẩn cũng không có trong bản chép lời.')", "t('The words of a hidden quote are also left out of the full text.','Lời của trích dẫn đang ẩn cũng không có trong phần chữ gốc.')"),
    ("t('Quotes, the transcript and times are the source’s own: they cannot be changed.','Trích dẫn, bản chép lời và mốc thời gian là của nguồn: không sửa được.')", "t('Quotes, the full text and page numbers are the document’s own: they cannot be changed.','Trích dẫn, chữ gốc và số trang là của tài liệu: không sửa được.')"),
];

/// The script of the page (or of its editor) in the words of a document.
pub fn script(text: &str) -> String {
    SCRIPT.iter().chain(&EDIT_SCRIPT).fold(text.to_string(), |text, (talk, document)| text.replace(talk, document))
}

/// The sentences of a failed job that name the transcript, each with what a document has there.
const JOB_MESSAGES: [(&str, &str); 3] = [
    (
        "Processing could not finish. Your transcript and completed sections are saved. Retry, switch provider, or import a transcript.",
        "Processing could not finish. Your document and completed sections are saved. Retry, switch provider, or import the document as text.",
    ),
    ("Transcript content hash does not match its snippets", "The saved text of the document does not match its check sum"),
    ("Source sections do not cover the complete transcript", "Source sections do not cover the complete document"),
];

/// The message of a failed job of a document. Any other message, such as the words of a provider, stays as it is.
pub fn job_message(message: &str) -> String {
    JOB_MESSAGES.iter().find(|(talk, _)| *talk == message).map_or(message, |(_, document)| document).to_string()
}

/// The words of the page itself around its parts.
pub struct PageWords {
    pub full_text: &'static str,
    pub about_full_text: &'static str,
    pub search: &'static str,
    pub footer: &'static str,
    pub not_read: &'static str,
}

pub fn page(vi: bool) -> PageWords {
    if vi {
        PageWords {
            full_text: "Tìm trong tài liệu gốc và phần để riêng",
            about_full_text: "Đoạn gốc của mỗi mục nằm trong chặng của mục đó. Phần AI không đọc nằm ở đây.",
            search: "Tìm trong tài liệu gốc",
            footer: "Một mô hình để khám phá tài liệu. Trang này đọc được khi không có Internet.",
            not_read: "AI không đọc phần này",
        }
    } else {
        PageWords {
            full_text: "Search the full text, and the parts set aside",
            about_full_text: "The document’s own words stand in the stop of their section. What the AI did not read stands here.",
            search: "Search the full text",
            footer: "A mental model for exploring the document. This page needs no internet connection.",
            not_read: "Not read by the AI",
        }
    }
}

/// The last line of the limitations of a piece made from a document.
pub fn checked_against(vi: bool) -> &'static str {
    if vi {
        "Nội dung đã được đối chiếu với chính tài liệu; những điều tác giả nêu chưa được kiểm chứng bằng nguồn bên ngoài."
    } else {
        "The content was checked against the document itself; what its authors state was not checked against other sources."
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Words that no text of the app about a document may hold, in small letters.
    const TALK: [&str; 9] = ["transcript", "speaker", "timestamp", "bản chép", "chép lời", "người nói", "diễn giả", "mốc thời gian", "video"];

    /// Each sentence of the lists stands in the texts of today: when one changes there, this test names it.
    #[test]
    fn every_sentence_of_the_lists_is_still_in_use() {
        let stages = ["extraction", "presentation", "lecture", "figures"].map(crate::skills::instructions).join("\n") + &crate::pipeline::all_instructions();
        for (talk, _) in INSTRUCTIONS {
            assert!(stages.contains(talk), "no instruction says: {talk}");
        }
        let reader = include_str!("../assets/reader/reader.js").replace("\r\n", "\n");
        for (talk, _) in SCRIPT {
            assert_eq!(reader.matches(talk).count(), 1, "reader.js: {talk}");
        }
        for (talk, _) in EDIT_SCRIPT {
            assert_eq!(include_str!("../assets/reader/reader-edit.js").matches(talk).count(), 1, "reader-edit.js: {talk}");
        }
    }

    /// F4: the messages of a job of a document say document, in every sentence that the app can write there.
    #[test]
    fn the_messages_of_a_job_of_a_document_say_document() {
        for (talk, document) in JOB_MESSAGES {
            let shown = job_message(talk);
            assert_eq!(shown, document);
            assert!(!TALK.iter().any(|word| shown.to_lowercase().contains(word)) && shown.contains("document"), "{shown}");
        }
        let other = "The provider refused the transcript of this request.";
        assert_eq!(job_message(other), other, "the words of a provider stay as they are");
        // The sentences of the model check are still written so.
        let models = include_str!("models.rs");
        assert!(JOB_MESSAGES[1..3].iter().all(|(talk, _)| models.contains(talk)));
    }

    /// F5: the line of the language is left out only when the language is not known.
    #[test]
    fn an_unknown_language_has_no_line_on_the_page_of_a_document() {
        let reader = include_str!("../assets/reader/reader.js").replace("\r\n", "\n");
        assert!(script(&reader).contains("if(!/^(unknown)?$/i.test(String(source.language??'').trim()))meta.append(el('span','',t('Source language: '"));
    }

    /// Every stage of a document is told what to do with a printed sign that nobody could read, and that it sees a part of
    /// the document only.
    #[test]
    fn every_stage_of_a_document_has_the_rules_of_trust() {
        for stage in ["extraction", "grounding", "synthesis", "presentation", "lecture", "added", "figures", "digest"] {
            let text = stage_instructions(stage, &crate::skills::instructions(stage));
            assert_eq!(text.matches("U+FFFD (\u{FFFD}) stands for a printed sign that could not be read").count(), 1, "{stage}");
            assert!(text.contains("never leave it out of a quote") && text.contains("Never say that the document lacks something"), "{stage}");
        }
        assert_eq!(stage_instructions("ask", ""), TRUST, "a stage without guidance has the rules too");
    }

    /// F29, F32, F37, F39: the steps that write, join and review the ideas of a document are told how to give a difference that is
    /// not significant, whom a note speaks to, and what a contradiction names. Another source is told nothing of it (AC-P8).
    #[test]
    fn the_steps_of_the_ideas_of_a_document_know_what_misleads_a_reader() {
        for stage in ["extraction", "synthesis", "grounding", "digest"] {
            let guidance = crate::skills::instructions(stage);
            let text = stage_instructions(stage, &guidance);
            for rule in ["not significant", "a person reads it, not a writer", "names both places", "never write that the authors do not say it", "do not add up to the whole", "names that work in its sentence"] {
                assert_eq!(text.matches(rule).count(), 1, "{stage}: {rule}");
                assert!(!guidance.contains(rule) && !crate::pipeline::all_instructions().contains(rule), "{stage}: {rule}");
            }
        }
    }

    #[test]
    fn the_instructions_for_a_document_speak_of_passages_and_authors() {
        for stage in ["extraction", "grounding", "synthesis", "presentation", "lecture", "added", "figures", "digest"] {
            let text = stage_instructions(stage, &crate::skills::instructions(stage)).to_lowercase();
            for word in TALK {
                assert!(!text.contains(word), "{stage}: {word}: {:?}", text.lines().find(|line| line.contains(word)));
            }
            assert!(text.contains("passage") && text.contains("authors"), "{stage}");
        }
        let rest = instructions(&crate::pipeline::all_instructions()).to_lowercase();
        for word in TALK {
            assert!(!rest.contains(word), "{word}: {:?}", rest.lines().find(|line| line.contains(word)));
        }
    }
}
