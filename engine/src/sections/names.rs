//! The words of common headings in English and Vietnamese, the numbers in front of a heading, and the labels of a title page
//! and of an author statement.

/// What a heading says about its section.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Abstract, summary, preface: it stands before the first section of the body.
    Front,
    /// A printed table of contents.
    Contents,
    Introduction,
    /// "Background": the introduction of some papers, and a part of the abstract of others.
    Background,
    Methods,
    /// Another common heading of the body.
    Body,
    /// What the authors state about themselves and their work: thanks, money, interests, data.
    Author,
    References,
    /// Not a common heading.
    Other,
}

const FRONT: &[&str] = &[
    "abstract", "summary", "author summary", "graphical abstract", "highlights", "keywords", "key words", "executive summary",
    "plain language summary", "significance", "significance statement", "preface", "foreword", "list of figures", "list of tables",
    "list of abbreviations", "tóm tắt", "tóm tắt luận văn", "tóm tắt luận án", "tóm tắt nội dung", "lời nói đầu", "từ khóa", "từ khoá",
    "danh mục hình", "danh mục hình ảnh", "danh mục hình vẽ", "danh mục các hình", "danh mục bảng", "danh mục bảng biểu", "danh mục các bảng",
    "danh mục chữ viết tắt", "danh mục từ viết tắt", "danh mục các từ viết tắt", "danh mục các chữ viết tắt",
];
const CONTENTS: &[&str] = &["contents", "table of contents", "mục lục"];
const INTRODUCTION: &[&str] = &[
    "introduction", "general introduction", "introduction and background", "mở đầu", "phần mở đầu", "lời mở đầu", "giới thiệu", "giới thiệu chung",
    "đặt vấn đề", "dẫn nhập", "nhập đề",
];
const BACKGROUND: &[&str] = &["background", "background and objectives", "background and aims"];
const METHODS: &[&str] = &[
    "method", "methods", "methodology", "materials and methods", "material and methods", "methods and materials", "patients and methods",
    "subjects and methods", "research methods", "research methodology", "experimental", "experimental section", "experimental procedures",
    "experimental methods", "online methods",
];
/// A Vietnamese heading of the methods goes on in many ways ("Phương pháp nghiên cứu", "Phương pháp thực nghiệm").
const METHODS_START: &[&str] = &["phương pháp", "vật liệu và phương pháp", "nguyên liệu và phương pháp", "nguyên vật liệu và phương pháp", "đối tượng và phương pháp"];
const BODY: &[&str] = &[
    "results", "result", "results and discussion", "results and discussions", "findings", "discussion", "discussions", "general discussion", "conclusion",
    "conclusions", "conclusion and future work", "conclusions and future work", "conclusions and recommendations", "discussion and conclusion",
    "discussion and conclusions", "limitations", "recommendations", "future work", "literature review", "related work", "theoretical background",
    "theoretical framework", "appendix", "appendices", "kết quả", "kết quả nghiên cứu", "kết quả và thảo luận", "kết quả và bàn luận",
    "kết quả nghiên cứu và thảo luận", "kết quả nghiên cứu và bàn luận", "thảo luận", "bàn luận", "kết luận", "kết luận và kiến nghị",
    "kết luận và khuyến nghị", "kết luận và đề nghị", "kiến nghị", "khuyến nghị", "tổng quan", "tổng quan tài liệu", "tổng quan nghiên cứu",
    "cơ sở lý thuyết", "cơ sở lí thuyết", "cơ sở lý luận", "cơ sở lí luận", "phụ lục",
];
const AUTHOR: &[&str] = &[
    "acknowledgement", "acknowledgements", "acknowledgment", "acknowledgments", "funding", "funding information", "financial support",
    "author contributions", "author contribution", "authors' contributions", "authors’ contributions", "author information", "about the author",
    "about the authors", "credit authorship contribution statement", "competing interests", "competing interest", "declaration of competing interest",
    "declaration of competing interests", "declaration of interests", "declaration of interest", "conflict of interest", "conflicts of interest",
    "conflict of interest statement", "disclosure", "disclosures", "disclosure statement", "data availability", "data availability statement",
    "data and code availability", "code availability", "availability of data and materials", "availability of data and material", "declarations",
    "ethics approval", "ethics approval and consent to participate", "ethics statement", "ethical approval", "consent for publication",
    "institutional review board statement", "informed consent statement", "publisher's note", "publisher’s note", "supporting information",
    "supplementary information", "supplementary material", "supplementary materials", "additional information", "lời cảm ơn", "lời cám ơn",
    "lời cam đoan", "xung đột lợi ích", "đóng góp của tác giả", "đóng góp của các tác giả", "nguồn tài trợ", "tài trợ", "tuyên bố về lợi ích",
];
const REFERENCES: &[&str] = &[
    "references", "reference", "reference list", "references and notes", "bibliography", "literature cited", "works cited", "tài liệu tham khảo",
    "danh mục tài liệu tham khảo", "danh mục tham khảo", "tham khảo",
];

/// The number in front of a heading ("3.1", "Chương 2") and the words after it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Numbered {
    pub number: Vec<u32>,
    /// It is written with the word "Chapter" or "Chương".
    pub chapter: bool,
    pub rest: String,
}

fn roman(word: &str) -> Option<u32> {
    let value = |ch: char| match ch {
        'I' => Some(1),
        'V' => Some(5),
        'X' => Some(10),
        _ => None,
    };
    let digits: Vec<u32> = word.chars().map(value).collect::<Option<_>>()?;
    let sum: i64 = digits.iter().enumerate().map(|(at, digit)| if digits.get(at + 1).is_some_and(|next| next > digit) { -i64::from(*digit) } else { i64::from(*digit) }).sum();
    u32::try_from(sum).ok().filter(|sum| *sum > 0)
}

/// Reads the number of a heading. "2021 was a dry year" and "3.5 g of coffee" have none.
pub fn numbered(text: &str) -> Option<Numbered> {
    let text = text.trim();
    let (first, rest) = text.split_once(char::is_whitespace).unwrap_or((text, ""));
    let end = |word: &str| word.trim_end_matches(['.', ':', ')']).to_string();
    if ["chương", "chapter", "phần", "part"].contains(&first.to_lowercase().as_str()) {
        let (number, after) = rest.trim_start().split_once(char::is_whitespace).unwrap_or((rest.trim_start(), ""));
        let number = end(number);
        let number = number.parse::<u32>().ok().or_else(|| roman(&number)).filter(|number| (1..=40).contains(number))?;
        return Some(Numbered { number: vec![number], chapter: true, rest: after.trim_start_matches([':', '.', '-', '–', '—', ' ']).to_string() });
    }
    let parts: Vec<u32> = end(first).split('.').map(|part| if part.len() <= 2 { part.parse::<u32>().ok() } else { None }).collect::<Option<_>>()?;
    let rest = rest.trim();
    let starts_big = rest.chars().next().is_some_and(char::is_uppercase);
    (parts.len() <= 5 && parts[0] <= 60 && starts_big).then(|| Numbered { number: parts, chapter: false, rest: rest.to_string() })
}

/// The number of a heading as it is written, without its point ("3.1", "IV", "Chapter 2"), and the words after it.
pub fn parted(title: &str) -> (Option<String>, String) {
    let numbered = numbered(title).map(|numbered| numbered.rest).filter(|rest| !rest.is_empty() && title.ends_with(rest.as_str()));
    let rest = match (numbered, title.split_once(". ")) {
        (Some(rest), _) => rest,
        (None, Some((number, after))) if roman(number).is_some() => after.to_string(),
        _ => return (None, title.trim_end_matches([':', '.', ' ']).to_string()),
    };
    let number = title[..title.len() - rest.len()].trim_end_matches([' ', '.', ':', ')', '-', '–', '—']).to_string();
    (Some(number), rest.trim_end_matches([':', '.', ' ']).to_string())
}

/// The words of a heading without its number and its last sign, in small letters.
pub fn bare(title: &str) -> String {
    let words = title.split_whitespace().collect::<Vec<_>>().join(" ");
    let rest = numbered(&words).map(|numbered| numbered.rest).filter(|rest| !rest.is_empty()).unwrap_or(words);
    // "IV. RESULTS": a number in Roman letters counts only in front of its point.
    let rest = match rest.split_once(". ") {
        Some((number, after)) if roman(number).is_some() => after.to_string(),
        _ => rest,
    };
    rest.trim_matches(|ch: char| ch.is_whitespace() || ".:–—-*#".contains(ch)).to_lowercase()
}

pub fn kind_of(title: &str) -> Kind {
    if title.chars().count() > 120 {
        return Kind::Other;
    }
    let bare = bare(title);
    let is = |list: &[&str]| list.contains(&bare.as_str());
    if is(REFERENCES) {
        Kind::References
    } else if is(AUTHOR) {
        Kind::Author
    } else if is(CONTENTS) {
        Kind::Contents
    } else if is(FRONT) {
        Kind::Front
    } else if is(INTRODUCTION) {
        Kind::Introduction
    } else if is(BACKGROUND) {
        Kind::Background
    } else if is(METHODS) || METHODS_START.iter().any(|start| bare.strip_prefix(start).is_some_and(|rest| rest.is_empty() || rest.starts_with(' '))) {
        Kind::Methods
    } else if is(BODY) {
        Kind::Body
    } else {
        Kind::Other
    }
}

/// The label in front of a paragraph: "Funding" in "Funding: This research received no external funding."
fn label(text: &str) -> Option<&str> {
    let (label, _) = text.split_once(':')?;
    (label.chars().count() <= 60).then(|| label.trim_start_matches(['*', ' ']).trim())
}

/// The paragraph is an author statement that names itself.
pub fn is_author_statement(text: &str) -> bool {
    label(text).is_some_and(|label| kind_of(label) == Kind::Author)
}

/// The paragraph names itself as something else than a detail of the title page.
pub fn has_own_name(text: &str) -> bool {
    let first = label(text).unwrap_or_else(|| text.split(' ').next().unwrap_or_default());
    matches!(kind_of(first), Kind::Front | Kind::Introduction | Kind::Body | Kind::Methods | Kind::Background) || first.to_lowercase().starts_with("abbreviation") || is_caption(text)
}

/// Dates, licence, addresses and the like of a title page.
pub fn is_title_detail(text: &str) -> bool {
    const LABELS: &[&str] = &[
        "citation", "cite this article", "how to cite", "academic editor", "academic editors", "editor", "edited by", "reviewed by", "handling editor", "received", "revised",
        "accepted", "published", "published online", "available online", "publisher's note", "publisher’s note", "copyright", "correspondence",
        "corresponding author", "peer review history", "e-mail", "email", "tel", "doi", "issn", "ngày nhận bài", "ngày nhận", "ngày sửa", "ngày chấp nhận", "ngày duyệt đăng",
        "tác giả liên hệ", "liên hệ",
    ];
    let small = text.trim_start_matches(['*', ' ']).to_lowercase();
    let short = text.chars().count() <= 300;
    label(&small).is_some_and(|label| LABELS.contains(&label))
        || small.starts_with('©')
        || small.starts_with("copyright ©")
        || short && (is_address(text) || small.contains("https://doi.org/") || small.starts_with("doi "))
}

/// The paragraph holds an address of electronic mail.
fn is_address(text: &str) -> bool {
    text.split_whitespace().any(|word| word.split_once('@').is_some_and(|(name, host)| !name.is_empty() && host.contains('.')))
}

/// Where the authors work.
pub fn is_affiliation(text: &str) -> bool {
    const PLACES: &[&str] = &[
        "department of", "university", "institute of", "school of", "faculty of", "laboratory", "laboratories", "hospital", "academy of", "trường đại học", "đại học", "bệnh viện", "viện ", "khoa ",
    ];
    let small = text.to_lowercase();
    let starts = small.trim_start_matches(|ch: char| !ch.is_alphabetic());
    let head: String = starts.chars().take(120).collect();
    // An address is a list of places.
    PLACES.iter().any(|place| head.contains(place)) && text.matches(',').count() >= 2
}

/// "Fig. 3", "Table 1", "Hình 2" at the start: a caption. "Figure 3b shows the ..." is a sentence and no caption.
pub fn is_caption(text: &str) -> bool {
    let small = text.trim_start().to_lowercase();
    let Some(rest) = ["figure", "fig.", "fig ", "table", "tab.", "scheme", "hình", "bảng", "biểu đồ", "sơ đồ"].iter().find_map(|word| small.strip_prefix(word)) else { return false };
    let rest = rest.trim_start();
    let number = rest.trim_start_matches(|ch: char| ch.is_ascii_digit() || ch == '.');
    if !rest.starts_with(|ch: char| ch.is_ascii_digit()) {
        return false;
    }
    // Letters keep their size in the text itself; the small form is only for the comparison of the words.
    let after: String = text.trim_start().chars().skip(small.chars().count() - number.chars().count()).collect();
    let part = after.starts_with(|ch: char| ch.is_ascii_lowercase()) && after.chars().nth(1).is_none_or(char::is_whitespace);
    let next = if part { &after[1..] } else { after.as_str() };
    !next.trim_start().starts_with(char::is_lowercase)
}

/// The numbers of the figures that a text names, in order. "Supplementary Fig. 2", "Fig. S1" and "Hình 3.1" do not count.
pub fn figures_in(text: &str) -> Vec<u32> {
    let words: Vec<&str> = text.split_whitespace().collect();
    let mut found = Vec::new();
    for (at, word) in words.iter().enumerate() {
        let small = word.trim_start_matches(|ch: char| !ch.is_alphanumeric()).to_lowercase();
        let Some(rest) = ["figures", "figure", "figs.", "figs", "fig.", "fig", "hình"].iter().find_map(|name| small.strip_prefix(name)) else { continue };
        let number = if rest.is_empty() { words.get(at + 1).copied().unwrap_or_default() } else { rest };
        let digits: String = number.chars().take_while(char::is_ascii_digit).collect();
        let mut after = number[digits.len()..].chars();
        let decimal = after.next() == Some('.') && after.next().is_some_and(|ch| ch.is_ascii_digit());
        let before = at.checked_sub(1).map(|at| words[at].to_lowercase()).unwrap_or_default();
        let extra = ["supplementary", "supplemental", "suppl.", "supp.", "data"].iter().any(|word| before.trim_start_matches('(') == *word);
        if let Ok(number) = digits.parse::<u32>() {
            if !decimal && !extra && digits.len() <= 2 {
                found.push(number);
            }
        }
    }
    found
}
