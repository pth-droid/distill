//! What the reader of a document sees as caveats and limits (change `paper-profile`, R1 and R4).
//!
//! The AI writes notes in every step: some are limits of the study, most are notes to itself ("the passages provided have no
//! Table 4", "cite the heading of the table too"). A real run gave 83 lines, another 98. Code cleans them:
//!
//! 1. A sentence that speaks of the input of the AI, or says that the document lacks something it has, is taken out
//!    (`absence`). So is a sentence about citations and checks, which no reader can use.
//! 2. An idea whose number stands nowhere in the document in this form keeps its text, becomes "uncertain", and says which
//!    number it is. Nothing is deleted for a false alarm, and no wrong number passes as checked.
//! 3. Of the limits at most eight are shown. The lines of the app always stay: pages that could not be read, figures that
//!    were not read, and what the content was checked against. The others come in this order: the document disagrees with
//!    itself; the study covers only some material; the authors or a cited work say it, and nobody tested it; the rest. In one group a
//!    line that more steps found comes first, then the shorter one. Lines that say the same thing are shown once.
//!
//! Everything that is taken out goes into the record of the run (`generation.json`, `document_checks`).

use serde_json::{json, Value};

use super::absence::{sentences, Document, Refusal};
use super::numbers::{Alarm, Fault};
use super::{list, text};

/// The most lines of limits that a reader sees.
pub const MOST_LIMITS: usize = 8;

/// Notes about citing and checking, not about the document. The English words stand in Vietnamese notes only as field names.
const BOOKKEEPING_VI: [&str; 44] = [
    "trích dẫn thêm", "cần trích", "cần dẫn", "cần bổ sung", "bổ sung trích", "chưa được dẫn", "dẫn chứng cho", "lưu ý nói", "lưu ý rằng tỷ lệ", "caveat", "evidence", "đối chiếu được", "được đối chiếu", "đối chiếu với", "chưa đối chiếu", "không đối chiếu",
    "kiểm tra được", "không thể kiểm", "không xác minh", "kiểm chứng được", "mục con", "bản ghi con", "đơn vị con", "đơn vị tri thức", "danh mục tài liệu", "nhãn quan hệ", "quan hệ r", "mối nối", "phần tổng hợp",
    "tóm tắt nêu", "phần giải thích", "giải thích nói", "summary", "explanation", "citation", "được trích dẫn chi tiết", "nhãn cột", "tiêu đề cột", "tôi không", "item", "bằng chứng đã dẫn", "số liệu được trích", "chỉ đối chiếu", "được đưa vào bằng chứng",
];
const BOOKKEEPING_EN: [&str; 14] = [
    "should cite", "needs a citation", "add a citation", "is not cited", "are not cited", "could not be checked", "cannot be checked", "cannot be verified", "could not be verified", "the cited evidence", "child idea", "this item", "the summary says", "the explanation says",
];
/// A line about a part of the document that one step saw: "this chapter only begins …".
const PARTIAL: [&str; 21] = [
    "phần này chỉ", "chương này chỉ", "nhóm này chỉ", "mục này chỉ", "chỉ gồm giới thiệu", "chỉ dựa trên phần", "phần này không", "chỉ có một phần", "chỉ gồm phần", "trong phần này", "ở phần này",
    "this section only", "this part only", "this chapter only", "only the introduction", "only part of", "based only on", "in this section", "this group", "in this part", "this chapter",
];

const DISAGREES: [&str; 22] = [
    "mâu thuẫn", "không khớp", "chưa khớp", "không nhất quán", "trong khi", "nhưng bảng", "khác với bảng", "không thống nhất", "trái với", "lệch với",
    "contradict", "inconsistent", "disagree", "does not match", "do not match", "conflicts with", "whereas", "while the table", "but the table", "differs from the", "at odds", "discrepan",
];
const SCOPE: [&str; 37] = [
    "chỉ một", "chỉ có một loại", "một loại", "một giống", "suy rộng", "khái quát", "chỉ áp dụng", "áp dụng cho", "phạm vi", "mẫu nhỏ", "cỡ mẫu", "mẫu chỉ", "chỉ gồm", "chỉ được", "quy mô", "chưa chắc", "không đo", "không thử",
    "only one", "one variety", "one type", "single", "small sample", "sample size", "generali", "applies only", "apply only", "limited to", "scope", "may differ", "short period", "no control group", "were not measured", "was not measured", "not tested", "observational", "self-reported",
];
const UNTESTED: [&str; 25] = [
    "giả thuyết", "suy luận", "gợi ý", "phỏng đoán", "đề xuất", "tài liệu được trích dẫn", "tài liệu được dẫn", "tài liệu khác", "nghiên cứu khác", "khả năng", "là của tác giả", "chưa được chứng minh", "cơ chế",
    "hypothes", "assum", "suggest", "speculat", "cited work", "cited stud", "other stud", "inferred", "not proven", "correlation", "causal", "mechanism",
];
/// Every line of this kind says what the last line of the app says.
const SAID_BY_THE_APP: [&str; 7] = ["kiểm chứng độc lập", "phát biểu của tác giả", "nhận định là của tác giả", "independently verified", "externally fact-checked", "not checked against other", "claims of the authors"];

/// The code of a review note that opens a line: `s01g0000_p_method: `.
fn opens_with_an_id(line: &str) -> bool {
    line.split_once(": ").is_some_and(|(id, _)| id.contains('_') && !id.contains(' ') && id.is_ascii())
}

fn useless(sentence: &str) -> bool {
    let small = sentence.to_lowercase();
    let names_an_id = small.split(|character: char| !character.is_ascii_alphanumeric()).any(|word| word.len() == 7 && word.starts_with('s') && word[1..].bytes().all(|byte| byte.is_ascii_digit()));
    names_an_id || opens_with_an_id(sentence) || BOOKKEEPING_EN.iter().any(|words| small.contains(words)) || !sentence.is_ascii() && BOOKKEEPING_VI.iter().any(|words| small.contains(words))
}

/// The words that may stand before "they" and "this" at the start of a sentence.
const JOINING: [&str; 32] = [
    "vì", "vậy", "thế", "do", "đó", "nên", "tuy", "nhiên", "theo", "ngoài", "ra", "sau", "nhưng", "và", "cũng", "với", "từ",
    "so", "therefore", "thus", "hence", "however", "and", "but", "also", "then", "for", "in", "from", "as", "moreover", "with",
];
const POINTERS: [&str; 24] = [
    "họ", "nó", "chúng", "điều này", "điều đó", "việc này", "việc đó", "kết quả này", "kết quả đó", "giá trị này", "giá trị đó", "con số này", "cách này", "đây là", "đó là",
    "they", "it", "this", "these", "those", "their", "its", "he", "she",
];

/// The subject of the sentence is a word that points back: "they chose 5%", "this gives a limit".
fn points_back(sentence: &str) -> bool {
    let small = sentence.to_lowercase();
    let words: Vec<&str> = small.split(|character: char| !character.is_alphanumeric()).filter(|word| !word.is_empty()).collect();
    (0..words.len().min(5)).take_while(|at| *at == 0 || JOINING.contains(&words[at - 1])).any(|at| {
        let rest = words[at..].join(" ") + " ";
        let itself = ["chúng tôi ", "this study ", "this work ", "this paper ", "this article "].iter().any(|own| rest.starts_with(own));
        !itself && POINTERS.iter().any(|pointer| rest.starts_with(&format!("{pointer} ")))
    })
}

/// A text without the sentences that `refused` takes out, and those sentences. `None` when nothing was taken out. A sentence
/// that points back to one that goes, goes as well: it would speak of nothing, or of something else.
fn without(text: &str, taken: &mut Vec<String>, refused: impl Fn(&str) -> bool) -> Option<String> {
    let parts = sentences(text);
    let mut kept: Vec<&str> = Vec::new();
    let mut gone = false;
    for (at, part) in parts.iter().enumerate() {
        // "Holm measured papaya; does not speak of mango": the subject stands before the semicolon.
        let before = at.checked_sub(1).map(|before| parts[before]).filter(|before| before.trim_end().ends_with(';'));
        gone = refused(part) && before.is_none_or(|before| refused(&format!("{before}{part}"))) || gone && points_back(part);
        if gone {
            taken.push(part.trim().to_string());
        } else {
            kept.push(part);
        }
    }
    if kept.len() == parts.len() {
        return None;
    }
    // What is left begins and ends as sentences do: "a; b. c" without b is "a. C".
    let mut left = String::new();
    for part in kept {
        let begins = left.trim_end().ends_with(['.', '!', '?']) || left.is_empty() && !text.starts_with(part);
        let small = part.chars().next().is_some_and(char::is_lowercase);
        if begins && small {
            left.extend(part.chars().next().into_iter().flat_map(char::to_uppercase));
            left.push_str(&part[part.chars().next().map_or(0, char::len_utf8)..]);
        } else {
            if left.trim_end().ends_with(';') && !small && part.chars().next().is_some_and(char::is_uppercase) {
                left = format!("{}. ", left.trim_end().trim_end_matches(';'));
            }
            left.push_str(part);
        }
    }
    let left = left.trim();
    Some(match left.strip_suffix(';') {
        Some(left) => format!("{left}."),
        None => left.to_string(),
    })
}

/// A part in brackets that is refused goes alone: "3–4 mg of fat (the pressure is not in the passages provided)".
fn without_brackets(text: &str, taken: &mut Vec<String>, refused: &impl Fn(&str) -> bool) -> String {
    let mut left = text.to_string();
    let mut from = 0;
    while let Some(open) = left[from..].find('(').map(|at| from + at) {
        let Some(close) = left[open..].find(')').map(|at| open + at) else { break };
        let inside = left[open + 1..close].to_string();
        if inside.split_whitespace().count() > 3 && refused(&inside) {
            taken.push(inside);
            let before = left[..open].trim_end().len();
            left.replace_range(before..=close, "");
            from = before;
        } else {
            from = close;
        }
    }
    left
}

/// What a note says about a number that is not in the document as an idea gives it. A direction in other words ("dưới 50",
/// "younger than 50") and a word that counts have no note: the check cannot be sure, so it only records them.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Difference {
    Missing,
    Form,
    Unit,
    Sign,
    Unread,
    Recorded,
}

fn difference(alarm: &Alarm) -> Difference {
    match alarm.fault {
        Fault::Missing if alarm.printed.starts_with(char::is_alphabetic) => Difference::Recorded,
        Fault::Missing | Fault::Citation => Difference::Missing,
        Fault::Sign | Fault::Power => Difference::Form,
        Fault::Unit => Difference::Unit,
        Fault::LostDirection => Difference::Sign,
        Fault::Unread => Difference::Unread,
        Fault::Direction | Fault::Label => Difference::Recorded,
    }
}

const ENDS: [&str; 2] = ["; hãy xem đoạn gốc.", "; see the original passage."];
const STARTS: [&str; 5] = ["Tài liệu không ghi ", "Tài liệu ghi ", "Dấu in trước ", "In the document, ", "The document "];

fn number_note(difference: Difference, numbers: &[String], vi: bool) -> String {
    let names = numbers.join(", ");
    let said = match (vi, difference) {
        (true, Difference::Missing | Difference::Recorded) => format!("Tài liệu không ghi {names} (có thể đã làm tròn hoặc chép sai)"),
        (true, Difference::Form) => format!("Tài liệu ghi {names} với dấu âm, dấu dương hoặc số mũ khác"),
        (true, Difference::Unit) => format!("Tài liệu ghi {names} với đơn vị khác"),
        (true, Difference::Sign) => format!("Tài liệu ghi {names} kèm một dấu như ≥ hoặc < ở trước"),
        (true, Difference::Unread) => format!("Dấu in trước {names} trong tài liệu không đọc được"),
        (false, Difference::Missing | Difference::Recorded) => format!("The document does not have {names} (it may be rounded or copied wrongly)"),
        (false, Difference::Form) => format!("The document has {names} with another minus sign, plus sign or power of ten"),
        (false, Difference::Unit) => format!("The document has {names} with another unit"),
        (false, Difference::Sign) => format!("The document has {names} with a sign such as ≥ or < before it"),
        (false, Difference::Unread) => format!("In the document, the printed sign before {names} could not be read"),
    };
    said + ENDS[usize::from(!vi)]
}

/// The numbers of some texts that the document does not have as they are written, with what is wrong with each.
fn wrong_numbers(document: &Document, texts: &[&str], output: &str) -> Vec<(Difference, String)> {
    let mut found: Vec<(Difference, String)> = Vec::new();
    for alarm in texts.iter().flat_map(|text| document.numbers().alarms(text, output)).filter(|alarm| alarm.fault != Fault::Label) {
        let one = (difference(&alarm), alarm.printed);
        if !found.contains(&one) {
            found.push(one);
        }
    }
    found
}

/// A note or a limit goes when it has a number that the document does not have, or has with another unit or sign.
fn has_a_wrong_number(document: &Document, line: &str, output: &str) -> bool {
    wrong_numbers(document, &[line], output).iter().any(|(kind, _)| !matches!(kind, Difference::Recorded | Difference::Sign))
}

/// Writes the notes and the record of the wrong numbers of an item. True when a reader sees one.
fn note_numbers(item: &mut Value, field: &str, id: &str, found: &[(Difference, String)], vi: bool, wrong: &mut Vec<Value>, other_form: &mut Vec<Value>) -> bool {
    let mut noted = false;
    // The most serious one is written last, so that it stands first.
    for (kind, name) in [(Difference::Recorded, "recorded"), (Difference::Unread, "sign_not_read"), (Difference::Sign, "sign_before_it"), (Difference::Unit, "unit"), (Difference::Form, "minus_or_power"), (Difference::Missing, "")] {
        let numbers: Vec<String> = found.iter().filter(|(other, _)| *other == kind).map(|(_, number)| number.clone()).collect();
        if numbers.is_empty() {
            continue;
        }
        if kind != Difference::Recorded {
            note_first(item, field, number_note(kind, &numbers, vi));
            noted = true;
        }
        if kind == Difference::Missing {
            wrong.push(json!({"id": id, "numbers": numbers}));
        } else {
            other_form.push(json!({"id": id, "numbers": numbers, "difference": name}));
        }
    }
    noted
}

/// Why something is uncertain when no other reason is left: what the app says of an idea, a connection and the conclusion, and
/// of each of them without a quoted passage.
const REASONS_VI: [&str; 4] = [
    "Các đoạn được trích chưa chứng minh được toàn bộ ý này.", "Các đoạn được trích chưa chứng minh được toàn bộ mối liên hệ này.", "Các đoạn được trích chưa chứng minh được toàn bộ kết luận này.", "Chưa có đoạn trích nào của tài liệu chứng minh điều này.",
];
const REASONS_EN: [&str; 4] = [
    "The quoted passages do not prove the whole of this idea.", "The quoted passages do not prove the whole of this connection.", "The quoted passages do not prove the whole of this conclusion.", "No passage of the document is quoted for this.",
];

/// A note that this pass wrote itself. It stays when the pass runs again.
fn of_the_app(note: &str) -> bool {
    let number = STARTS.iter().any(|start| note.starts_with(start)) && ENDS.iter().any(|end| note.ends_with(end));
    number || REASONS_VI.contains(&note) || REASONS_EN.contains(&note)
}

/// Nothing is uncertain without a reason that a reader sees: gives one when no other is there. True when it did.
fn give_a_reason(item: &mut Value, status: &str, field: &str, quoted: bool, kind: usize, vi: bool) -> bool {
    if item[status] != "uncertain" || !list(item, field).is_empty() {
        return false;
    }
    let reasons = if vi { REASONS_VI } else { REASONS_EN };
    item[field] = json!([reasons[if quoted { kind } else { 3 }]]);
    true
}

/// Puts a note first, once.
fn note_first(item: &mut Value, field: &str, note: String) {
    if let Some(notes) = item.get_mut(field).and_then(Value::as_array_mut) {
        if !notes.iter().any(|known| *known == note) {
            notes.insert(0, json!(note));
        }
    }
}

/// What stands as the summary of an idea when the check took out all of it: the first line of the explanation that says
/// something by itself, which moves up. Else the reader is sent to the quoted words. Never the title: that would look like a
/// summary and say nothing.
fn another_summary(item: &mut Value, vi: bool) {
    let explanation = text(item, "explanation").to_string();
    let parts = sentences(&explanation);
    if let Some(at) = parts.iter().position(|part| !points_back(part) && part.trim_end().ends_with('.')) {
        item["summary"] = json!(parts[at].trim());
        item["explanation"] = json!(parts.iter().enumerate().filter(|(other, _)| *other != at).map(|(_, part)| *part).collect::<String>().trim());
        return;
    }
    item["summary"] = json!(match (list(item, "evidence").is_empty(), vi) {
        (false, true) => "Xem câu được trích của ý này.",
        (false, false) => "See the quoted words of this idea.",
        (true, true) => "Ý này không có tóm tắt đã được kiểm tra.",
        (true, false) => "This idea has no checked summary.",
    });
    if item["status"] == "source" {
        item["status"] = json!("uncertain");
    }
}

/// Words that a reader understands, because the page shows the passage behind an idea.
const SHOWN: [(&str, &str); 2] = [("đoạn gốc", "tài liệu"), ("đoạn này", "tài liệu")];

/// Why a sentence of an idea or a note goes. "The original passage says …" may stay.
fn refusal_in_an_idea(document: &Document, sentence: &str, cited: &str) -> Option<Refusal> {
    match document.refusal_with(sentence, cited)? {
        Refusal::Input => {
            let plain = SHOWN.iter().fold(sentence.to_lowercase(), |text, (words, plain)| text.replace(words, plain));
            document.refusal_with(&plain, cited)
        }
        refusal => Some(refusal),
    }
}

/// Cleans the ideas, the connections and the conclusion of a document, and returns what was done.
pub fn clean_ideas(document: &Document, knowledge: &mut Value) -> Value {
    let vi = text(knowledge, "language") == "vi";
    let output = text(knowledge, "language").to_string();
    // A note may not bring a number that nobody finds in the document, such as one that the AI calculated.
    let refused_note = |sentence: &str, cited: &str| refusal_in_an_idea(document, sentence, cited).is_some() || has_a_wrong_number(document, sentence, &output);
    let (mut taken_out, mut wrong, mut elsewhere, mut reasons, mut replaced, mut other_form) = (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for (kind, list_name) in ["units", "relationships"].into_iter().enumerate() {
        for item in knowledge.get_mut(list_name).and_then(Value::as_array_mut).into_iter().flatten() {
            let id = text(item, "id").to_string();
            let mut taken = Vec::new();
            let cited = document.cited_text(item);
            let refused = |sentence: &str| refusal_in_an_idea(document, sentence, &cited).is_some();
            let mut no_summary = false;
            for field in ["summary", "explanation"] {
                let before = text(item, field).to_string();
                let open = without_brackets(&before, &mut taken, &refused);
                let after = without(&open, &mut taken, refused).unwrap_or(open);
                if after != before && !before.is_empty() {
                    no_summary |= after.is_empty() && field == "summary";
                    item[field] = json!(after);
                }
            }
            if no_summary {
                another_summary(item, vi);
                replaced.push(json!(id));
            }
            clean_notes(item, "caveats", &mut taken, &|sentence: &str| refused_note(sentence, &cited));
            if list(item, "evidence").is_empty() {
                if give_a_reason(item, "status", "caveats", false, kind, vi) {
                    reasons.push(json!(id));
                }
                taken_out.extend(taken.into_iter().map(|sentence| json!({"id": id, "text": sentence})));
                continue;
            }
            let found = wrong_numbers(document, &["title", "label", "summary", "explanation"].map(|field| text(item, field)), &output);
            if found.is_empty() {
                let cited = document.cited(item);
                let alarms: Vec<String> = ["title", "label", "summary", "explanation"].iter().flat_map(|field| cited.alarms(text(item, field), &output)).map(|alarm| alarm.printed).collect();
                if !alarms.is_empty() {
                    elsewhere.push(json!({"id": id, "numbers": alarms}));
                }
            } else if note_numbers(item, "caveats", &id, &found, vi, &mut wrong, &mut other_form) && item["status"] == "source" {
                item["status"] = json!("uncertain");
            }
            if give_a_reason(item, "status", "caveats", true, kind, vi) {
                reasons.push(json!(id));
            }
            taken_out.extend(taken.into_iter().map(|sentence| json!({"id": id, "text": sentence})));
        }
    }
    let mut taken = Vec::new();
    clean_notes(knowledge, "main_conclusion_caveats", &mut taken, &|sentence: &str| refused_note(sentence, ""));
    let found = wrong_numbers(document, &[text(knowledge, "main_conclusion")], &output);
    if note_numbers(knowledge, "main_conclusion_caveats", "main_conclusion", &found, vi, &mut wrong, &mut other_form) {
        knowledge["main_conclusion_status"] = json!("uncertain");
    }
    let quoted = !list(knowledge, "main_conclusion_evidence").is_empty();
    if give_a_reason(knowledge, "main_conclusion_status", "main_conclusion_caveats", quoted, 2, vi) {
        reasons.push(json!("main_conclusion"));
    }
    taken_out.extend(taken.into_iter().map(|sentence| json!({"id": "main_conclusion", "text": sentence})));
    json!({"sentences_taken_out": taken_out, "numbers_not_in_the_document": wrong, "numbers_in_another_form": other_form, "numbers_of_another_passage": elsewhere, "reasons_added": reasons, "summaries_replaced": replaced})
}

/// Of a review note that lost its first half: the sentences that say by themselves which part of the document says what.
/// Nothing when another sentence stands among them. An instruction to the writer is no part of it.
fn told_by_the_document(note: &str) -> Option<String> {
    const PLACES: [&str; 20] = [
        "phần ", "bảng ", "hình ", "tài liệu ", "tác giả ", "bài báo ", "đoạn nói về ", "mục ",
        "the results", "the method", "the introduction", "the abstract", "the conclusion", "the discussion", "the paper", "the authors", "the document", "table ", "figure ", "section ",
    ];
    let told: Vec<&str> = sentences(note).into_iter().filter(|part| !["Nên ", "Cần ", "Add ", "It should ", "Please "].iter().any(|word| part.starts_with(word))).collect();
    let names_its_place = |part: &&str| {
        let small = part.to_lowercase();
        let start = ["trong khi đó, ", "tuy nhiên, ", "ngược lại, ", "however, ", "in contrast, "].iter().find_map(|word| small.strip_prefix(word)).unwrap_or(&small);
        PLACES.iter().any(|place| start.starts_with(place)) && !["phần tóm tắt", "phần giải thích", "mục này"].iter().any(|own| start.starts_with(own))
    };
    (!told.is_empty() && told.iter().all(names_its_place)).then(|| told.concat().trim().to_string())
}

fn clean_notes(item: &mut Value, field: &str, taken: &mut Vec<String>, refused: &impl Fn(&str) -> bool) {
    let Some(notes) = item.get_mut(field).and_then(Value::as_array_mut) else { return };
    let drop = |sentence: &str| refused(sentence) || useless(sentence);
    let review = |note: &str| ["Source review: ", "Kiểm tra nguồn: "].iter().any(|prefix| note.trim_start().starts_with(prefix));
    notes.retain_mut(|note| {
        let before = note.as_str().unwrap_or_default().to_string();
        if of_the_app(&before) {
            return true;
        }
        let open = without_brackets(&before, taken, &drop);
        let after = without(&open, taken, drop).unwrap_or(open);
        // The rest of a review note says nothing without its first half ("In fact, the table has …").
        if review(&before) && after != before {
            let told = told_by_the_document(&after);
            let left = sentences(&after).into_iter().map(str::trim).filter(|part| told.as_ref().is_none_or(|told| !told.contains(part)));
            taken.extend(left.filter(|part| !part.is_empty()).map(str::to_string));
            *note = json!(told.unwrap_or_default());
            return note != "";
        }
        let empty = !after.chars().any(char::is_alphabetic);
        *note = json!(after);
        !empty
    });
}

/// The words of a line that carry its meaning, to see two lines that say the same.
fn content(line: &str) -> Vec<String> {
    line.to_lowercase().split(|character: char| !character.is_alphanumeric()).filter(|word| word.chars().count() > 2).map(str::to_string).collect()
}

/// Two lines say the same when most words of the shorter one stand in the other.
fn alike(one: &[String], other: &[String]) -> bool {
    let (short, long) = if one.len() <= other.len() { (one, other) } else { (other, one) };
    let shared = short.iter().filter(|word| long.contains(word)).count();
    short.is_empty() || shared * 10 >= short.len() * 6
}

fn group(line: &str) -> usize {
    let small = line.to_lowercase();
    [&DISAGREES[..], &SCOPE[..], &UNTESTED[..]].iter().position(|words| words.iter().any(|word| small.contains(word))).unwrap_or(3)
}

/// The figures of the document, which nobody read: only their captions and what the text says about them.
fn figures_line(document: &Document, vi: bool) -> Option<String> {
    let figures = document.figures();
    let names = match figures {
        [] => return None,
        [one] => one.to_string(),
        [first, .., last] if (*last - *first) as usize + 1 == figures.len() && figures.len() > 2 => format!("{first}–{last}"),
        _ => figures.iter().map(u32::to_string).collect::<Vec<_>>().join(", "),
    };
    Some(if vi { format!("AI không xem hình vẽ: những gì chỉ có trong Hình {names} thì không có ở đây.") } else { format!("The AI did not look at the pictures: what is only in Figure {names} is not here.") })
}

/// Chooses the limits that the reader sees. `own` are the lines of the app, the last of which stays last. Returns every line
/// that is not shown, with the reason.
pub fn choose(document: &Document, knowledge: &mut Value, own: &[String]) -> Value {
    let vi = text(knowledge, "language") == "vi";
    let mut own: Vec<String> = own.to_vec();
    if let Some(line) = figures_line(document, vi) {
        own.insert(own.len().saturating_sub(1), line);
    }
    let all: Vec<String> = list(knowledge, "limitations").iter().filter_map(Value::as_str).filter(|line| !own.iter().any(|own| own == line)).map(str::to_string).collect();
    let mut left_out = Vec::new();
    // (group, how often it was said, line, its words)
    let mut found: Vec<(usize, usize, String, Vec<String>)> = Vec::new();
    for line in &all {
        let small = line.to_lowercase();
        let why = if opens_with_an_id(line) {
            Some("review_note")
        } else if PARTIAL.iter().any(|words| small.contains(words)) {
            Some("part_of_the_document")
        } else if SAID_BY_THE_APP.iter().any(|words| small.contains(words)) {
            Some("said_by_the_app")
        } else {
            None
        };
        if let Some(why) = why {
            left_out.push(json!({"text": line, "why": why}));
            continue;
        }
        let mut taken = Vec::new();
        let kept = without(line, &mut taken, |sentence| refusal_in_an_idea(document, sentence, "").is_some() || useless(sentence)).unwrap_or_else(|| line.clone());
        if kept.is_empty() {
            let why = match document.refused(line, "") {
                Some(Refusal::Input) => "speaks_of_the_input",
                Some(Refusal::Found(_)) => "the_document_has_it",
                Some(Refusal::Unchecked) => "cannot_be_checked",
                None => "about_citing",
            };
            left_out.push(json!({"text": line, "why": why}));
            continue;
        }
        if has_a_wrong_number(document, &kept, text(knowledge, "language")) {
            left_out.push(json!({"text": line, "why": "a_number_is_not_in_the_document"}));
            continue;
        }
        let words = content(&kept);
        let kind = group(&kept);
        match found.iter_mut().find(|(other_kind, _, _, other)| *other_kind == kind && alike(&words, other)) {
            Some((_, count, _, _)) => {
                *count += 1;
                left_out.push(json!({"text": line, "why": "said_already"}));
            }
            None => found.push((kind, 1, kept, words)),
        }
    }
    found.sort_by(|one, other| one.0.cmp(&other.0).then(other.1.cmp(&one.1)));
    let room = MOST_LIMITS.saturating_sub(own.len());
    left_out.extend(found.iter().skip(room).map(|(_, _, line, _)| json!({"text": line, "why": "more_than_eight"})));
    let of_the_app = own.len();
    let last = own.pop();
    let shown: Vec<String> = found.into_iter().take(room).map(|(_, _, line, _)| line).chain(own).chain(last).collect();
    knowledge["limitations"] = json!(shown);
    json!({"written": all.len(), "shown": shown.len(), "of_the_app": of_the_app, "left_out": left_out})
}

/// One more line of the app for a document, before the last line. The list stays at eight: the last line of the AI gives way.
/// `own` is the number of lines of the app, which stand behind the ones of the AI.
pub fn add_line(limitations: &mut Vec<Value>, line: &str, own: &mut usize) {
    if limitations.iter().any(|known| known == line) {
        return;
    }
    limitations.insert(limitations.len().saturating_sub(1), json!(line));
    *own += 1;
    if limitations.len() > MOST_LIMITS && limitations.len() > *own {
        limitations.remove(limitations.len() - *own - 1);
    }
}

#[cfg(test)]
#[path = "limit_tests.rs"]
mod tests;
