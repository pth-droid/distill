//! What a denial is (change `paper-profile`, R1): a sentence that says of the document, or of its authors, that they do not
//! state, give, report or contain something. The check in `absence` looks up only such a sentence.
//!
//! A result is no denial: "no association was seen", "no new hydrate was found". Neither is a condition of the study ("2,074
//! people had no data on tea") nor a claim of a cited work ("Holm et al. do not name the pressure"). So the words alone do not
//! decide. It counts who does not tell, or what is missing. Where that stays open, the sentence is kept.

/// How a phrase must be used to deny something.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Use {
    /// Only a text or an author does this: "không nêu". A denial also without a subject.
    Tell,
    /// A result or a person can do it as well: "không cho biết", "not report". It needs the document or its authors.
    Say,
    /// The same, and authors can also give things to people: "did not give the participants tea".
    Give,
    /// Only a document can lack it in this sense: "the paper lacks", "bài thiếu số liệu".
    Hold,
    /// "Không có số liệu về …": of the document, or without a subject. "45 người không có số liệu" is a condition.
    Have,
    /// What is lacking stands before: "is not stated".
    Untold,
    /// The same, and it can be said of people: "were not given coffee".
    Ungiven,
    /// What is lacking stands before, and the place behind must be the document: "không có trong tài liệu".
    Within,
}

use Use::*;

const PHRASES: [(&str, Use); 137] = [
    ("không nêu", Tell), ("chưa nêu", Tell), ("không ghi", Tell), ("chưa ghi", Tell), ("không đề cập", Tell), ("chưa đề cập", Tell), ("không nhắc", Tell), ("không trình bày", Tell), ("chưa trình bày", Tell),
    ("không nói rõ", Tell), ("chưa nói rõ", Tell), ("không nói đến", Tell), ("không nói tới", Tell), ("không nói về", Tell), ("không bàn", Tell), ("không chỉ rõ", Tell), ("không đưa số", Tell), ("không liệt kê", Tell),
    ("không thấy nêu", Tell), ("không thấy ghi rõ", Tell), ("không thấy đề cập", Tell), ("không thấy nhắc", Tell), ("không thấy nói", Tell), ("không thấy trình bày", Tell), ("không thấy mô tả", Tell),
    ("không thấy tài liệu", Tell), ("không thấy bài", Tell), ("không thấy tác giả", Tell), ("không thấy nguồn", Tell),
    ("không cho biết", Say), ("chưa cho biết", Say), ("không báo cáo", Say), ("không mô tả", Say), ("chưa mô tả", Say), ("không giải thích", Say), ("chưa giải thích", Say),
    ("không cung cấp", Give), ("chưa cung cấp", Give), ("không đưa ra", Give), ("chưa đưa ra", Give),
    ("không kèm", Hold), ("không chứa", Hold), ("thiếu số liệu", Hold), ("thiếu thông tin", Hold), ("thiếu giá trị", Hold), ("thiếu dữ liệu", Hold), ("thiếu chi tiết", Hold),
    ("không có kết quả", Hold), ("chưa có kết quả", Hold), ("không có giá trị", Hold), ("không có phần", Hold), ("không có bảng", Hold), ("không có hình", Hold),
    ("không có số liệu", Have), ("chưa có số liệu", Have), ("không có dữ liệu", Have), ("không có thông tin", Have), ("không có chi tiết", Have), ("không có con số", Have),
    ("không được nêu", Untold), ("chưa được nêu", Untold), ("không được trình bày", Untold), ("không được mô tả", Untold), ("không được báo cáo", Untold), ("không được đề cập", Untold), ("không được nhắc", Untold),
    ("không được cho biết", Untold), ("không được giải thích", Untold), ("không được ghi", Ungiven), ("không được cung cấp", Ungiven),
    ("không có trong", Within), ("không nằm trong", Within), ("không thấy trong", Within), ("không xuất hiện trong", Within),
    ("not state", Tell), ("not mention", Tell), ("not specify", Tell), ("not discuss", Tell), ("not say", Tell), ("no mention of", Tell), ("fails to state", Tell), ("fail to state", Tell), ("without stating", Tell),
    ("not report", Say), ("not describe", Say), ("not explain", Say), ("not indicate", Say), ("not name", Say), ("not list", Say),
    ("not give", Give), ("not provide", Give), ("without giving", Give),
    ("not include", Hold), ("not contain", Hold), ("lacks", Hold), ("lack", Hold), ("omits", Hold), ("omit", Hold), ("leaves out", Hold), ("leave out", Hold), ("no result", Hold), ("no value", Hold), ("no table", Hold), ("no figure", Hold), ("lack of data", Hold), ("lack of information", Hold),
    ("no data", Have), ("no information", Have), ("no detail", Have), ("no number", Have), ("no figure for", Have),
    ("not stated", Untold), ("not mentioned", Untold), ("not specified", Untold), ("not discussed", Untold), ("not described", Untold), ("not explained", Untold), ("not reported", Untold), ("not named", Untold),
    ("stated nowhere", Untold), ("given nowhere", Untold), ("reported nowhere", Untold), ("nowhere stated", Untold), ("nowhere given", Untold), ("nowhere reported", Untold), ("not given", Ungiven), ("not provided", Ungiven),
    ("not in", Within), ("not included in", Within), ("not listed in", Within), ("not found in", Within), ("missing from", Within), ("missing in", Within), ("absent from", Within), ("nowhere in", Within), ("not shown in", Within), ("not contained in", Within),
];

/// The document and its parts, as the one who does not tell. A word with another meaning is left out by the word beside it.
const DOCUMENT: [&str; 47] = [
    "tài liệu", "bài báo", "bài viết", "bài", "nguồn", "văn bản", "báo cáo", "luận văn", "luận án", "đoạn", "bảng", "hình", "phần", "chương", "mục", "phụ lục", "chú thích", "chú giải", "tóm tắt", "kết luận", "công thức", "phương trình", "câu gốc", "dòng số", "dòng tiêu đề",
    "paper", "document", "article", "text", "source", "section", "table", "figure", "abstract", "conclusion", "passage", "caption", "chapter", "appendix", "report", "thesis", "manuscript", "equation", "title", "page", "summary", "excerpt",
];
const OTHER_WORDS: [(&str, &[&str]); 11] = [
    ("phần", &["lớn", "trăm", "nhiều", "tử"]), ("hình", &["dạng", "thành", "thái", "thức"]), ("mục", &["tiêu", "đích"]), ("chương", &["trình"]), ("nguồn", &["nước", "năng", "điện", "cung", "nhiệt", "sáng"]), ("bài", &["tập", "thuốc"]),
    ("bảng", &["màu"]), ("đoạn", &["đường"]), ("table", &["salt"]), ("source", &["of"]), ("figure", &["of"]),
];
/// The authors and their study.
const AUTHORS: [&str; 14] = ["tác giả", "họ", "chúng tôi", "nhóm nghiên cứu", "nghiên cứu này", "nghiên cứu", "authors", "author", "they", "we", "researchers", "this study", "the study", "present study"];
/// A cited work: its claims are its own.
const CITED: [&str; 20] = [
    "cộng sự", "et al", "tác giả khác", "tác giả đó", "nhóm khác", "nghiên cứu khác", "nghiên cứu trước", "nghiên cứu của", "nghiên cứu đó", "các nghiên cứu", "công trình", "tài liệu khác", "được trích dẫn", "other author", "other stud", "previous stud", "earlier stud", "another stud", "studies", "cited work",
];
/// People and samples: what they do not have or do not say is a condition or a result of the study.
const PEOPLE: [&str; 24] = [
    "người", "bệnh nhân", "phụ nữ", "nam giới", "tình nguyện viên", "đối tượng", "trẻ", "chuột", "nhóm", "mẫu", "ca",
    "participants", "patients", "people", "women", "men", "subjects", "volunteers", "children", "adults", "mice", "rats", "group", "samples",
];
/// What people report, or not.
const EVENTS: [&str; 11] = ["tác dụng phụ", "biến cố", "triệu chứng", "tử vong", "phản ứng phụ", "adverse", "side effect", "symptom", "death", "injur", "complication"];
/// What only a document has, so that "not in there" is said of a document.
const PARTS: [&str; 12] = ["hình", "bảng", "đường cong", "số liệu", "dữ liệu", "nội dung", "giá trị", "the curve", "the figure", "the table", "the data", "the values"];
/// Words that carry no subject.
const FILLERS: [&str; 34] = [
    "cũng", "thì", "vẫn", "còn", "và", "hoàn", "toàn", "hề", "đều", "lại", "tuy", "nhiên", "ngoài", "ra", "nhưng", "mà", "and", "but", "also", "does", "do", "did", "is", "are", "was", "were", "there", "has", "have", "had", "it", "however", "or", "quite",
];
/// Where a clause ends, so that the subject of an earlier one is not read as the subject of this one.
const CLAUSES: [&str; 22] = [", ", "; ", ": ", "(", " – ", " nhưng ", " mà ", " và ", " còn ", " trong khi ", " nên ", " vì ", " rằng ", " but ", " and ", " while ", " whereas ", " so ", " because ", " that ", " which ", " although "];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Subject {
    Document,
    Authors,
    Other,
    Nobody,
}

fn tokens(text: &str) -> Vec<&str> {
    text.split(|character: char| !character.is_alphanumeric()).filter(|word| !word.is_empty()).collect()
}

/// Where `words` stand in `tokens`, whole.
fn places(tokens: &[&str], words: &str) -> Vec<usize> {
    let words: Vec<&str> = words.split(' ').collect();
    if words.len() > tokens.len() { return Vec::new() }
    tokens.windows(words.len()).enumerate().filter(|(_, window)| *window == &words[..]).map(|(at, _)| at).collect()
}

fn names(tokens: &[&str], list: &[&str]) -> bool {
    list.iter().any(|words| !places(tokens, words).is_empty())
}

/// The document or a part of it is the subject, and not only named in passing ("the shape of the curve in the paper").
fn is_document(tokens: &[&str]) -> bool {
    DOCUMENT.iter().any(|words| places(tokens, words).into_iter().any(|at| {
        let next = tokens.get(at + words.split(' ').count()).copied().unwrap_or_default();
        let before = at.checked_sub(1).map(|before| tokens[before]).unwrap_or_default();
        let passing = at > 1 && ["trong", "của", "từ", "in", "of", "from", "by"].contains(&before) || at > 2 && before == "the" && ["in", "of", "from", "by"].contains(&tokens[at - 2]);
        !passing && before != "giai" && !OTHER_WORDS.iter().any(|(word, others)| word == words && others.contains(&next))
    }))
}

fn is_cited(clause: &str) -> bool {
    CITED.iter().any(|words| clause.contains(words)) || clause.match_indices('[').any(|(at, _)| clause[at + 1..].starts_with(|next: char| next.is_ascii_digit()))
}

/// Who does it: the subject in the clause before the phrase, or in the clause before that one when it has none.
/// The second value is the clause that has it, when it is not the clause of the phrase.
fn subject(before: &str) -> (Subject, Option<&str>) {
    let mut rest = before;
    let mut inherited = false;
    loop {
        // "This part describes the material and the method, and gives no result": "and" joins two things there.
        let ends = |sign: &&&str| !(inherited && [" và ", " and "].contains(*sign));
        let (clause, left) = match CLAUSES.iter().filter(ends).filter_map(|sign| rest.rfind(sign).map(|at| (at + sign.len(), at))).max() {
            Some((from, at)) => (&rest[from..], &rest[..at]),
            None => (rest, ""),
        };
        let tokens: Vec<&str> = tokens(clause).into_iter().filter(|word| !FILLERS.contains(word)).collect();
        if !tokens.is_empty() {
            let who = if is_cited(clause) {
                Subject::Other
            } else if is_document(&tokens) {
                Subject::Document
            } else if AUTHORS.iter().any(|words| places(&tokens, words).into_iter().any(|at| *words != "nghiên cứu" && *words != "the study" || at + words.split(' ').count() == tokens.len())) {
                Subject::Authors
            } else {
                Subject::Other
            };
            return (who, inherited.then_some(clause));
        }
        if left.is_empty() {
            return (Subject::Nobody, None);
        }
        rest = left;
        inherited = true;
    }
}

/// Words by which a passage says itself that something is not known or not given.
const SAID_BY_A_PASSAGE: [&str; 24] = [
    "not reported", "not recorded", "not available", "unavailable", "no data", "no information", "missing", "unknown", "not known", "not provided", "not given", "not specified", "not stated", "not described", "not report ", "not state ", "lack of",
    "không có số liệu", "không có dữ liệu", "không có thông tin", "chưa có số liệu", "chưa có dữ liệu", "chưa rõ", "không được ghi nhận",
];

/// The cited passage says itself that something is not given, so a sentence that says so tells what the document says.
pub fn said_by(passages: &str) -> bool {
    let small = passages.to_lowercase();
    SAID_BY_A_PASSAGE.iter().any(|words| small.contains(words))
}

/// The part of a sentence that says what the document lacks, in small letters. None when the sentence is no denial.
pub fn missing_part(sentence: &str) -> Option<String> {
    let small = sentence.to_lowercase();
    let mut found: Vec<(usize, usize, Use)> = Vec::new();
    for (words, kind) in PHRASES {
        for (at, _) in small.match_indices(words) {
            let end = at + words.len();
            let next = small[end..].strip_prefix('s').unwrap_or(&small[end..]);
            let whole = !next.starts_with(char::is_alphabetic) && !small[..at].ends_with(char::is_alphabetic);
            // "Không ghi nhận" is "did not observe".
            if whole && !["nhận", "được"].iter().any(|word| small[end..].trim_start().starts_with(word)) {
                found.push((at, end, kind));
            }
        }
    }
    // The longest phrase of a place, and what is lacking before a phrase counts first ("the rate, which is not stated").
    found.sort_by_key(|(at, end, kind)| (!matches!(kind, Untold | Ungiven | Within), *at, std::cmp::Reverse(*end)));
    let mut seen = Vec::new();
    for (at, end, kind) in found {
        if seen.contains(&at) {
            continue;
        }
        seen.push(at);
        if let Some(part) = missing(&small, at, end, kind) {
            return Some(part);
        }
    }
    None
}

fn missing(small: &str, at: usize, end: usize, kind: Use) -> Option<String> {
    let behind = &small[end..];
    let next: Vec<&str> = tokens(behind).into_iter().take(4).collect();
    let people = names(&next, &PEOPLE);
    let who = match (kind, subject(&small[..at])) {
        // "The ratio is about the diet; no number 27:1 in the text": the second half stands alone. "45 people, no data" does not.
        (Have, (Subject::Other, Some(clause))) if !is_cited(clause) && !names(&tokens(clause), &PEOPLE) => Subject::Nobody,
        (_, (who, _)) => who,
    };
    let told_of_the_document = |place: &str| { let place: Vec<&str> = tokens(place).into_iter().take(5).collect(); is_document(&place) || names(&place, &AUTHORS) };
    match kind {
        Untold | Ungiven | Within => {
            let clause = small[..at].rsplit(", ").next().unwrap_or_default().rsplit(['(', ':']).next().unwrap_or_default().trim();
            // A comma may stand inside a list: "các điều kiện 120 °C, 1400 kPa không có trong …".
            let lacking = if clause.split_whitespace().count() > 3 { clause } else { small[..at].trim() };
            let head: Vec<&str> = tokens(clause).into_iter().filter(|word| !FILLERS.contains(word) && !["the", "các", "những", "một", "a"].contains(word)).take(3).collect();
            let by = ["by ", "bởi ", "bằng "].iter().find_map(|word| behind.trim_start().strip_prefix(word)).filter(|by| !["số", "con số", "chữ", "lời"].iter().any(|word| by.starts_with(word)));
            let denies = !is_cited(clause) && by.is_none_or(told_of_the_document) && match kind {
                Untold => !EVENTS.iter().any(|words| clause.contains(words)),
                // "Were not given coffee": a thing stands behind.
                Ungiven => !names(&head, &PEOPLE) && !behind.trim_start().starts_with("to ") && !behind.trim_start().starts_with("cho "),
                _ => told_of_the_document(behind) || PARTS.iter().any(|words| small[..at].contains(words)) && next.first().is_none_or(|word| ["đó", "there", "it"].contains(word)),
            };
            denies.then(|| lacking.to_string())
        }
        _ => {
            let denies = match (kind, who) {
                (_, Subject::Other) => false,
                (Tell, _) | (_, Subject::Document) => true,
                (Say, Subject::Authors) => true,
                (Give, Subject::Authors) => !people,
                (Have, Subject::Nobody) => !(names(&tokens(behind), &PEOPLE) && behind.contains(|character: char| character.is_ascii_digit())),
                _ => false,
            };
            // What stands behind the words, up to the next clause. The comma of "7,5" ends nothing.
            let part = [", ", "(", ":", " but ", " nhưng "].iter().fold(behind, |part, sign| part.split(sign).next().unwrap_or_default());
            // "does not state it, the pressure" and other empty ends: then the whole rest counts.
            denies.then(|| if part.split_whitespace().count() < 2 { behind.to_string() } else { part.to_string() })
        }
    }
}

#[cfg(test)]
#[path = "denial_tests.rs"]
mod tests;
