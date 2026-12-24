use super::*;

/// A sentence of the body with this many characters.
fn prose(word: &str, count: usize) -> String {
    let mut text = format!("{word} was measured in the same way as before");
    while text.chars().count() < count {
        text.push_str(" and it was written down");
    }
    format!("{}.", text.chars().take(count - 1).collect::<String>().trim_end())
}

fn plain(text: &str, page: usize) -> Paragraph {
    Paragraph { text: text.into(), pages: vec![page], ..Paragraph::default() }
}

fn body(text: &str, page: usize) -> Paragraph {
    Paragraph { size: 1.0, font: "Serif".into(), pure: true, ..plain(text, page) }
}

fn head(text: &str, page: usize, size: f32) -> Paragraph {
    Paragraph { size, font: "Sans".into(), bold: true, pure: true, ..plain(text, page) }
}

fn entry(title: &str, level: usize, page: usize) -> Entry {
    Entry { title: title.into(), level, page: Some(page) }
}

fn titles(structure: &Structure) -> Vec<(&str, usize, usize)> {
    structure.sections.iter().map(|section| (section.title.as_str(), section.level, section.at)).collect()
}

fn names(structure: &Structure) -> Vec<String> {
    structure
        .stops
        .iter()
        .map(|stop| match &stop.name {
            Name::Heading(title) => title.clone(),
            Name::Joined(first, last) => format!("{first} to {last}"),
            Name::Figures { section, figures } => format!("{section} {figures:?}"),
            other => format!("{other:?}"),
        })
        .collect()
}

/// A paper without any style: its headings are lines like the others.
fn paper(blocks: &[(&str, usize)]) -> Vec<Paragraph> {
    blocks.iter().enumerate().flat_map(|(page, (title, length))| [plain(title, page), plain(&prose(title, *length), page)]).collect()
}

/// An entry of the outline that points to a wrong page is put where its words stand; an entry whose words are nowhere is
/// left out; the entry above all others is the title.
#[test]
fn the_text_decides_the_place_of_an_outline_entry() {
    let mut text = vec![plain("Coffee and heat", 0)];
    text.extend(paper(&[("1. Introduction", 900), ("2. Methods", 900), ("3. Results", 900), ("4. Conclusions", 900)]));
    text.push(plain("References", 3));
    text.push(plain("1. Smith, A. Results. J. Food 2014, 11, 2–9.", 3));
    let outline = [entry("Coffee and heat", 0, 0), entry("Introduction", 1, 0), entry("Methods", 1, 1), entry("Results", 1, 2), entry("Lost words", 1, 2), entry("Conclusions", 1, 3), entry("References", 1, 1)];
    let found = structure(&text, &outline);
    assert_eq!(found.step, Step::Outline);
    assert_eq!(titles(&found), [("1. Introduction", 1, 1), ("2. Methods", 1, 3), ("3. Results", 1, 5), ("4. Conclusions", 1, 7), ("References", 1, 9)]);
}

/// An outline whose words are mostly not in the text (names of figures, numbers of slides) is not used.
#[test]
fn an_outline_of_other_words_gives_way_to_the_next_step() {
    let text = paper(&[("Introduction", 900), ("Methods", 900), ("Results", 900)]);
    let outline = [entry("fig1.eps", 0, 0), entry("fig2.eps", 0, 1), entry("Results", 0, 2)];
    assert_eq!(structure(&text, &outline).step, Step::Words);
}

/// The style tells headings from the body: no size and no font is fixed, the words are not common ones, and the larger style
/// is the higher level. Short labels of a figure, all in one style, are no headings.
#[test]
fn a_type_style_that_stands_over_paragraphs_is_a_heading() {
    let mut text = Vec::new();
    for (page, title) in ["Why it rained", "What the river did", "Who paid for it"].iter().enumerate() {
        text.push(head(title, page + 1, 1.3));
        text.push(body(&prose("First", 700), page + 1));
        text.push(head(&format!("A closer look at {page}"), page + 1, 1.1));
        text.push(body(&prose("Second", 400), page + 1));
        text.extend(["Cycle one", "Cycle two", "Cycle three", "Cycle four"].map(|label| Paragraph { font: "Label".into(), ..head(label, page + 1, 1.2) }));
    }
    let found = structure(&text, &[]);
    assert_eq!(found.step, Step::Style);
    assert_eq!(found.sections.iter().map(|section| (section.title.as_str(), section.level)).collect::<Vec<_>>(), [
        ("Why it rained", 1), ("A closer look at 0", 2), ("What the river did", 1), ("A closer look at 1", 2), ("Who paid for it", 1), ("A closer look at 2", 2),
    ]);
}

/// Without a style: common headings that stand alone and an unbroken chain of numbers. A numbered list in the body and the
/// numbers of the reference list are no headings.
#[test]
fn words_and_numbers_find_the_headings_and_no_entry_of_the_references() {
    let mut text = paper(&[("1. Introduction", 600), ("2. Materials and Methods", 200), ("2.1. Chemicals", 500), ("2.2. Fat Extraction", 500), ("3. Results", 700)]);
    text.insert(2, plain("1. Weigh the beans before the test", 0));
    text.insert(3, plain("2. Dry the beans for two days", 0));
    text.push(plain("4. Conclusions", 5));
    text.push(plain(&prose("End", 500), 5));
    text.push(plain("References", 6));
    text.extend(["1. Esquivel P Functional properties of coffee", "2. Fadai N A heat and mass study", "5. Oxidation of Fats"].map(|line| plain(line, 6)));
    let found = structure(&text, &[]);
    assert_eq!(found.step, Step::Words);
    assert_eq!(titles(&found).iter().map(|(title, level, _)| (*title, *level)).collect::<Vec<_>>(), [
        ("1. Introduction", 1), ("2. Materials and Methods", 1), ("2.1. Chemicals", 2), ("2.2. Fat Extraction", 2), ("3. Results", 1), ("4. Conclusions", 1), ("References", 1),
    ]);
    assert!(found.aside[text.len() - 4..].iter().all(|group| *group == Some(Group::References)));
}

/// Numbers alone are no chain of headings: one of them must be a common heading.
#[test]
fn a_numbered_list_without_a_common_heading_makes_no_sections() {
    let text = paper(&[("1. Weigh the beans", 300), ("2. Dry the beans", 300), ("3. Grind the beans", 300)]);
    assert_eq!(structure(&text, &[]).step, Step::Parts);
}

/// A Vietnamese thesis: "Chương 1" with its name on the next line, sub-sections, thanks before the start.
#[test]
fn a_vietnamese_thesis_has_its_chapters() {
    let mut text = vec![plain("LỜI CẢM ƠN", 0), plain(&prose("Tôi", 400), 0), plain("MỞ ĐẦU", 1), plain(&prose("Cà phê", 600), 1)];
    for (number, name) in ["TỔNG QUAN TÀI LIỆU", "PHƯƠNG PHÁP NGHIÊN CỨU", "KẾT QUẢ VÀ BÀN LUẬN"].iter().enumerate() {
        text.push(plain(&format!("CHƯƠNG {}", number + 1), number + 2));
        text.push(plain(name, number + 2));
        for part in 1..=2 {
            text.push(plain(&format!("{}.{part}. Phần nhỏ thứ {part}", number + 1), number + 2));
            text.push(plain(&prose("Mẫu", 500), number + 2));
        }
    }
    text.extend([plain("KẾT LUẬN", 6), plain(&prose("Nhiệt", 500), 6), plain("TÀI LIỆU THAM KHẢO", 7), plain("1. Nguyễn Văn A, Cà phê Việt Nam, 2020", 7)]);
    let found = structure(&text, &[]);
    assert_eq!(found.step, Step::Words);
    assert_eq!(names(&found), ["MỞ ĐẦU", "CHƯƠNG 1 TỔNG QUAN TÀI LIỆU", "CHƯƠNG 2 PHƯƠNG PHÁP NGHIÊN CỨU", "CHƯƠNG 3 KẾT QUẢ VÀ BÀN LUẬN", "KẾT LUẬN"]);
    assert_eq!(found.sections.iter().filter(|section| section.level == 2).count(), 6);
    assert_eq!(found.aside[..2], [Some(Group::Author); 2]);
    assert_eq!(found.aside[text.len() - 1], Some(Group::References));
}

/// Only a printed table of contents names the sections. Its page numbers are not the pages of the file, and the lines of the
/// table are no headings.
#[test]
fn a_printed_table_of_contents_names_the_sections() {
    let names_of = ["Why it rained", "What the river did", "Who paid for it", "Where we go now"];
    let mut text = vec![plain("The flood of the valley", 0), plain("Contents", 1)];
    text.extend(names_of.iter().enumerate().map(|(at, name)| plain(&format!("{name} ........ {}", at * 2 + 1), 1)));
    for (at, name) in names_of.iter().enumerate() {
        text.push(plain(name, at * 2 + 2));
        text.push(plain(&prose("Water", 800), at * 2 + 2));
    }
    // The same words again, on another page: the page of the table decides.
    text.insert(9, plain("Who paid for it", 4));
    let found = structure(&text, &[]);
    assert_eq!(found.step, Step::Contents);
    assert_eq!(titles(&found), [("Why it rained", 1, 6), ("What the river did", 1, 8), ("Who paid for it", 1, 11), ("Where we go now", 1, 13)]);
    assert_eq!(names(&found), names_of);
}

/// The lines of a table of contents can run into one paragraph, because their points reach the edge.
#[test]
fn a_table_of_contents_in_one_paragraph_is_read_line_by_line() {
    assert_eq!(contents_lines("Why it rained ........ 1 What the river did . . . . . 12 | Who paid…… 20"), [
        ("Why it rained".to_string(), 1),
        ("What the river did".to_string(), 12),
        ("Who paid".to_string(), 20),
    ]);
    assert_eq!(contents_lines("Mở đầu 3"), [("Mở đầu".to_string(), 3)]);
    assert!(contents_lines("It rained for ... two days.").is_empty());
}

/// No headings at all: the first mention of each figure divides the text. A caption that floats before its mention, a
/// supplementary figure and a later mention do not.
#[test]
fn a_document_without_headings_is_divided_at_its_figures() {
    let text = [
        prose("Opening", 400),
        "Fig. 2 A caption that stands too early.".into(),
        "The curve in Fig. 1 goes up, as in Supplementary Fig. 2 of the same work.".into(),
        prose("After", 400),
        "Then (Figure 2a) goes down, not as Fig. 1.".into(),
        prose("Later", 400),
        "Hình 3 cho thấy điều đó, khác với Hình 3.1.".into(),
    ]
    .map(|text| plain(&text, 0));
    let found = structure(&text, &[]);
    assert_eq!(found.step, Step::Figures);
    assert_eq!(names(&found), ["Overview", " [1]", " [2]", " [3]"]);
    assert_eq!(found.stops.iter().map(|stop| stop.at).collect::<Vec<_>>(), [0, 2, 4, 6]);
    // One figure is no division.
    assert_eq!(structure(&text[..4], &[]).step, Step::Parts);
}

/// Nothing to go by: even parts of about 7,500 characters, cut only between paragraphs, at most 12. A short text is one part.
#[test]
fn a_document_with_nothing_is_cut_into_even_parts() {
    let text: Vec<Paragraph> = (0..30).map(|at| plain(&prose("Water", 1000), at / 3)).collect();
    let found = structure(&text, &[]);
    assert_eq!((found.step, names(&found)), (Step::Parts, vec!["Part(1)".into(), "Part(2)".into(), "Part(3)".into(), "Part(4)".into()]));
    assert!(found.stops.windows(2).all(|pair| (6..=9).contains(&(pair[1].at - pair[0].at))));
    let long: Vec<Paragraph> = (0..300).map(|at| plain(&prose("Water", 1000), at / 3)).collect();
    assert_eq!(structure(&long, &[]).stops.len(), MAXIMUM_STOPS);
    assert!(structure(&text[..3], &[]).stops.is_empty());
}

/// The stops of a section with more than a third of the text: its sub-sections, its own text when it is long enough. A
/// third level stays inside. A methods section is not divided.
#[test]
fn a_large_section_gives_a_stop_for_each_sub_section() {
    let text = paper(&[("1. Introduction", 1000), ("2. Methods", 200), ("2.1. Beans", 2500), ("2.2. Heat", 2500), ("3. Results", 900), ("3.1. Water", 2500), ("3.1.1. More water", 900), ("3.2. Fat", 2500), ("4. Conclusions", 500)]);
    assert_eq!(names(&structure(&text, &[])), ["1. Introduction", "2. Methods", "3. Results", "3.1. Water", "3.2. Fat", "4. Conclusions"]);
    // A short text of its own goes with the first sub-section, which then starts at the heading of the section.
    let mut short = text.clone();
    short[9] = plain("A word before.", 4);
    let found = structure(&short, &[]);
    assert_eq!(names(&found), ["1. Introduction", "2. Methods", "3.1. Water", "3.2. Fat", "4. Conclusions"]);
    assert_eq!((found.stops[2].at, found.stops[2].sections.clone()), (8, vec![4, 5, 6]));
}

/// A large section without sub-sections is divided at its figures; everything before the introduction is the overview.
#[test]
fn a_large_section_without_sub_sections_is_divided_at_its_figures() {
    let mut text = paper(&[("Abstract", 800), ("Introduction", 900), ("Results", 900)]);
    text.extend(["The first is in Fig. 1.", "The second is in Fig. 2."].iter().flat_map(|line| [plain(line, 3), plain(&prose("Water", 1500), 3)]));
    text.extend(paper(&[("Discussion", 900)]));
    assert_eq!(names(&structure(&text, &[])), ["Overview", "Introduction", "Results [1]", "Results [2]", "Discussion"]);
}

/// A text between the abstract and the first heading has no name in the document: it is a stop of its own.
#[test]
fn an_opening_without_a_heading_is_its_own_stop() {
    let mut text = vec![Paragraph { size: 1.2, ..body(&prose("Summary", 700), 0) }, body(&prose("Since", 900), 0), body(&prose("Then", 900), 1)];
    for title in ["Results", "Methods"] {
        text.extend([head(title, 2, 1.3), body(&prose(title, 900), 2)]);
    }
    let found = structure(&text, &[]);
    assert_eq!(names(&found), ["Overview", "Opening", "Results", "Methods"]);
    assert_eq!(found.stops[1].at, 1);
}

/// Forty sections in three levels: at most 12 stops, and every section is in the list of one of them.
#[test]
fn neighbours_join_when_there_are_more_than_twelve_stops() {
    let mut text = Vec::new();
    for chapter in 1..=14 {
        text.push(Paragraph { heading: Some(1), text: format!("Topic {chapter}"), ..Paragraph::default() });
        text.push(Paragraph { text: prose("Water", 200 + chapter * 50), ..Paragraph::default() });
        text.push(Paragraph { heading: Some(2), text: format!("Part of topic {chapter}"), ..Paragraph::default() });
        text.push(Paragraph { text: prose("Water", 300), ..Paragraph::default() });
        text.push(Paragraph { heading: Some(3), text: format!("Piece of topic {chapter}"), ..Paragraph::default() });
        text.push(Paragraph { text: prose("Water", 300), ..Paragraph::default() });
    }
    let found = structure(&text, &[]);
    assert_eq!((found.step, found.sections.len(), found.stops.len()), (Step::Headings, 42, 12));
    assert_eq!(names(&found)[0], "Topic 1 to Topic 2");
    assert_eq!(found.stops.iter().flat_map(|stop| stop.sections.clone()).collect::<Vec<_>>(), (0..42).collect::<Vec<_>>());
}

/// Title page, author statements and references are set aside; the title, the abstract and the keywords are read.
#[test]
fn what_the_ai_does_not_read_is_set_aside() {
    let small = |text: &str, page: usize| Paragraph { size: 0.8, ..body(text, page) };
    let mut text = vec![
        head("Coffee and the heat of roasting", 0, 1.8),
        body("Ann Bee¹, Cee Dee²", 0),
        small("¹ Department of Food, University of Somewhere, 12345 Town, Country", 0),
        small("Received: 9 June 2021", 0),
        small("Citation: Bee, A.; Dee, C. Coffee and the heat", 0),
        small("of roasting. Food 2021, 1, 1.", 0),
        body(&format!("Abstract: {}", prose("Coffee", 400)), 0),
        body("Keywords: coffee; heat", 0),
        small("Funding: Nobody paid for this work.", 0),
    ];
    for title in ["Introduction", "Results", "Conclusions"] {
        text.extend([head(title, 1, 1.2), body(&prose(title, 900), 1)]);
    }
    text.extend([body("Author Contributions: A.B. wrote the text.", 2), body("Conflicts of Interest: None.", 2), head("References", 2, 1.2), body("1. Smith, A. Heat. J. Food 2014, 11, 2–9.", 2)]);
    let found = structure(&text, &[]);
    use Group::*;
    assert_eq!(found.aside, [
        None, Some(TitlePage), Some(TitlePage), Some(TitlePage), Some(TitlePage), Some(TitlePage), None, None, Some(Author),
        None, None, None, None, None, None, Some(Author), Some(Author), Some(References), Some(References),
    ]);
}

/// A bibliography with a few words before it: nothing is set aside, because almost nothing would be left.
#[test]
fn a_document_of_references_keeps_them() {
    let mut text = paper(&[("Introduction", 200), ("Conclusions", 200), ("References", 100)]);
    text.extend((1..40).map(|at| plain(&format!("{at}. Smith, A. Heat and water in the bean. J. Food 2014, 11, {at}–99."), 3)));
    assert!(structure(&text, &[]).aside.iter().all(Option::is_none));
}

/// A wrong "References" in the middle of a document may not keep most of it from the AI in silence: when more than half of the
/// text would be set aside, nothing is. Under a half, the list is set aside as usual.
#[test]
fn more_than_half_of_a_document_is_never_set_aside() {
    let with_list = |entries: usize| {
        let mut text = paper(&[("Introduction", 1500), ("Conclusions", 1500), ("References", 100)]);
        text.extend((1..=entries).map(|at| plain(&format!("{at}. Smith, A. Heat and water in the bean, and the salt under it. J. Food 2014, 11, {at}–99."), 3)));
        structure(&text, &[]).aside.iter().filter(|group| group.is_some()).count()
    };
    assert_eq!(with_list(25), 27, "the heading, its first line and the entries: under a half");
    assert_eq!(with_list(45), 0, "more than a half");
}

/// The record beside the passages: pages from 1, ids of the passages, and the chapters in the language of the piece. A passage
/// that was cut for the AI keeps its mark, and passages that are not the ones of the document give no record.
#[test]
fn the_record_names_the_passages_of_the_source() {
    let mut text = paper(&[("Abstract", 300), ("Introduction", 400), ("Conclusions", 400)]);
    text.push(plain("References", 3));
    text.push(Paragraph { places: vec![Place { page: 3, left: 10.0, bottom: 20.04, right: 100.0, top: 30.0 }], ..plain("1. Smith, A. Heat.", 3) });
    let snippets: Vec<Value> = text.iter().enumerate().map(|(at, paragraph)| json!({"id": format!("s{:06}", at + 1), "text": paragraph.text})).collect();
    let mut source = json!({"snippets": snippets, "metadata": {"title": "T"}});
    let before = source.clone();
    attach(&mut source, &text[1..], &[]);
    assert_eq!(source["metadata"][FIELD], json!({"version": 1, "step": "parts", "sections": [], "stops": [], "aside": {}, "places": {}}), "a document, and no more is known");
    assert_eq!((read_by_ai(&source).len(), chapters(&source, true)), (text.len(), None));
    attach(&mut source, &text, &[]);
    let record = &source["metadata"][FIELD];
    assert_eq!(record["step"], "words");
    assert_eq!(record["sections"][3], json!({"title": "References", "level": 1, "page": 4, "from": "s000007"}));
    assert_eq!(record["aside"], json!({"s000007": "references", "s000008": "references"}));
    assert_eq!((&record["places"]["s000001"], &record["places"]["s000008"]), (&json!([[1]]), &json!([[4, 10.0, 20.0, 100.0, 30.0]])));
    assert_eq!(source["snippets"], before["snippets"], "the passages do not change");
    assert_eq!(chapters(&source, true).unwrap(), [("Tổng quan", 0), ("Introduction", 2), ("Conclusions", 4)].map(|(title, start)| Chapter { title: title.into(), start }));
    assert_eq!(set_aside(&source, "s000008.p002"), Some("references"));
    assert_eq!(read_by_ai(&source).len(), 6);
    assert_eq!((read_by_ai(&before).len(), chapters(&before, true)), (8, None));
}

#[test]
fn a_part_and_a_figure_are_named_in_the_language_of_the_piece() {
    let part = json!({"kind": "part", "number": 1, "page": 1, "last_page": 3});
    assert_eq!([title_of(&part, true), title_of(&part, false)], ["Phần 1, trang 1–3", "Part 1, pages 1–3"]);
    assert_eq!(title_of(&json!({"kind": "part", "number": 2, "page": null, "last_page": null}), false), "Part 2");
    let figures = json!({"kind": "figures", "title": "Results", "figures": [2, 3]});
    assert_eq!([title_of(&figures, true), title_of(&figures, false)], ["Results, Hình 2–3", "Results, Fig. 2–3"]);
}

/// A source of a document: its passages with the record beside them.
fn source_of(paragraphs: &[Paragraph], outline: &[Entry]) -> Value {
    let snippets: Vec<Value> = paragraphs.iter().enumerate().map(|(at, paragraph)| json!({"id": format!("s{:06}", at + 1), "text": paragraph.text})).collect();
    let mut source = json!({"snippets": snippets, "metadata": {"document_kind": "pdf"}});
    attach(&mut source, paragraphs, outline);
    source
}

/// R2: a place is the section by its number, or by its heading when it has none, and the page.
#[test]
fn a_place_is_a_section_and_a_page() {
    let mut text = vec![plain("Coffee and heat in a dark room", 0), plain(&prose("Start", 300), 0)];
    text.extend(paper(&[("1. Introduction", 400), ("2. Methods", 400), ("3. Results", 400), ("3.1. Loss of water", 400), ("Conclusions", 400)]));
    text[9].pages = vec![3, 4];
    let source = source_of(&text, &[]);
    let (en, vi) = (Places::new(&source, false).unwrap(), Places::new(&source, true).unwrap());
    let of = |places: &Places, ids: &[&str]| places.of(ids.iter().copied());
    assert_eq!(of(&en, &["s000002"]).unwrap(), "page 1", "before the first heading there is only a page");
    assert_eq!(of(&en, &["s000010"]).unwrap(), "section 3.1, pages 4–5");
    assert_eq!(of(&vi, &["s000010"]).unwrap(), "mục 3.1, trang 4–5");
    assert_eq!(of(&en, &["s000012"]).unwrap(), "section “Conclusions”, page 5");
    assert_eq!(of(&vi, &["s000012"]).unwrap(), "mục “Conclusions”, trang 5");
    assert_eq!(of(&en, &["s000003", "s000004", "s000006"]).unwrap(), "section 1, page 1; section 2, page 2", "a section is named once");
    assert_eq!(of(&en, &["s000003", "s000005", "s000007", "s000012"]).unwrap(), "section 1, page 1 to section “Conclusions”, page 5");
    assert_eq!(of(&en, &["s000010.p002"]).unwrap(), "section 3.1, pages 4–5", "a part of a passage that was cut for the AI");
    assert_eq!(of(&en, &["s000099"]), None);
    assert_eq!(en.between("s000003", "s000005"), ["s000003", "s000004", "s000005"]);
    assert!(Places::new(&json!({"snippets": [{"id": "s000001", "text": "One."}], "metadata": {}}), true).is_none(), "no document");
    // Without pages the section alone; without headings the part that Distill made.
    let words: Vec<Paragraph> = text.iter().map(|paragraph| Paragraph { pages: vec![], ..paragraph.clone() }).collect();
    let bare = source_of(&words, &[]);
    assert_eq!(of(&Places::new(&bare, true).unwrap(), &["s000010"]).unwrap(), "mục 3.1");
    assert_eq!(of(&Places::new(&bare, true).unwrap(), &["s000001"]).unwrap(), "phần mở đầu");
    let even: Vec<Paragraph> = (0..20).map(|at| plain(&prose("Bean", 900), at / 4)).collect();
    assert_eq!(of(&Places::new(&source_of(&even, &[]), false).unwrap(), &["s000020"]).unwrap(), "part 2, page 5");
}

/// The full text by section: each heading opens its group, what the AI did not read comes last, and no passage is lost.
#[test]
fn the_full_text_stands_in_the_groups_of_its_sections() {
    let mut text = paper(&[("Abstract", 300), ("1. Introduction", 400), ("1.1. Beans", 400), ("2. Conclusions", 400), ("Acknowledgements", 100)]);
    text.extend([plain("References", 5), plain("1. Smith, A. Heat.", 6)]);
    let source = source_of(&text, &[]);
    let groups = full_text(&source, false);
    let seen: Vec<(&str, usize, Option<&str>, bool, usize)> = groups.iter().map(|group| (group.title.as_str(), group.level, group.pages.as_deref(), group.aside, group.ids.len())).collect();
    assert_eq!(
        seen,
        [("Abstract", 1, Some("page 1"), false, 1), ("1. Introduction", 1, Some("page 2"), false, 1), ("1.1. Beans", 2, Some("page 3"), false, 1), ("2. Conclusions", 1, Some("page 4"), false, 1), ("Author statements", 1, Some("page 5"), true, 2), ("References", 1, Some("pages 6–7"), true, 2)]
    );
    assert_eq!(groups[1].head.as_deref(), Some("s000003"));
    let mut all: Vec<&String> = groups.iter().flat_map(|group| group.head.iter().chain(&group.ids)).collect();
    all.sort();
    assert_eq!(all.len(), text.len(), "every passage once");
    all.dedup();
    assert_eq!(all.len(), text.len());
    assert_eq!(full_text(&source, true)[4].title, "Phần ghi của tác giả");
    // Statements at the start and at the end do not stand on the pages between them.
    let mut apart = source.clone();
    let last = groups[4].ids.last().unwrap();
    apart["metadata"][FIELD]["places"][last] = json!([[9]]);
    assert_eq!(full_text(&apart, false)[4].pages.as_deref(), Some("pages 5, 9"));
}

/// The group of the overview has the name that its chapter has, also when the stop starts at a line that is set aside.
#[test]
fn the_overview_has_one_name_when_the_name_of_the_journal_stands_above_it() {
    let mut text = vec![plain("Journal of Beans", 0), plain(&prose("In short", 300), 0)];
    text.extend(paper(&[("1. Introduction", 400), ("2. Conclusions", 400)]));
    let mut source = source_of(&text, &[]);
    source["metadata"][FIELD]["aside"]["s000001"] = json!("title_page");
    let first = source["metadata"][FIELD]["stops"][0].clone();
    assert_eq!((&first["kind"], &first["from"]), (&json!("overview"), &json!("s000001")));
    assert_eq!(full_text(&source, false)[0].title, title_of(&first, false));
}

/// A part that Distill made says so: the whole document without headings, and a section that is divided by its figures.
#[test]
fn the_page_knows_what_distill_divided_itself() {
    let mut text = paper(&[("Introduction", 500), ("Results", 900)]);
    text.extend([plain("The first loss is in Fig. 1, and it is small.", 1), plain(&prose("Loss", 2500), 1), plain("The colour is in Fig. 2, and it is dark.", 2), plain(&prose("Colour", 2500), 2)]);
    text.extend(paper(&[("Conclusions", 500)]));
    let source = source_of(&text, &[]);
    let groups = full_text(&source, true);
    assert!(!divided_by_distill(&source));
    assert_eq!(groups.iter().map(|group| (group.title.as_str(), group.by_figures)).collect::<Vec<_>>(), [("Introduction", false), ("Results", true), ("Results, Hình 2", true), ("Conclusions", false)]);
    let knowledge = json!({"sections": [{"id": "a", "snippet_ids": ["s000003", "s000004"]}, {"id": "b", "snippet_ids": ["s000009"]}], "chapters": [{"id": "one", "section_ids": ["a"]}, {"id": "two", "section_ids": ["b"]}]});
    let data = page_data(&source, &source, &knowledge, true).unwrap();
    assert_eq!(data["chapters"], json!({"one": {"pages": "trang 2", "by_figures": true}, "two": {"pages": "trang 1", "by_figures": false}}));
    assert_eq!((&data["kind"], &data["divided"]), (&json!("PDF"), &json!(false)));
    let even: Vec<Paragraph> = (0..20).map(|at| plain(&prose("Bean", 900), at / 4)).collect();
    assert!(divided_by_distill(&source_of(&even, &[])));
}

/// AC-P23: the title of the file when it is a real one, else the largest text of the first page, else nothing.
#[test]
fn the_title_is_the_title_of_the_document() {
    let title = head("Heat and water in the beans of a dry year", 0, 1.8);
    let page = [body("Article", 0), title.clone(), body(&prose("Heat", 400), 0), head("1. Introduction", 1, 1.2), body(&prose("Beans", 400), 1)];
    let of = |named: Option<&str>| title_of_document(named, &page, "paper-final.pdf");
    let largest = Some("Heat and water in the beans of a dry year".to_string());
    assert_eq!(of(Some("Heat and Water in the Beans of a Dry Year")).unwrap(), "Heat and Water in the Beans of a Dry Year", "good metadata");
    for bad in ["", "  ", "Microsoft Word - paper_v3.doc", "paper-final", "applsci-11-06324", "manuscript 12.docx", "Untitled document", "PowerPoint Presentation", "Beans\u{FFFD} and heat", "Salt under the roof of another paper"] {
        assert_eq!(of(Some(bad)), largest, "bad metadata: {bad:?}");
    }
    assert_eq!(of(None), largest);
    // A title in two lines of one style is one title.
    let two = [head("Heat and water in the beans", 0, 1.8), head("of a dry year", 0, 1.8), body(&prose("Heat", 400), 0), body(&prose("Beans", 400), 1)];
    assert_eq!(title_of_document(None, &two, "a.pdf"), largest);
    // Neither: every letter has one size.
    let flat = [body("Heat and water in the beans", 0), body(&prose("Heat", 400), 0)];
    assert_eq!(title_of_document(None, &flat, "a.pdf"), None);
    assert_eq!(title_of_document(Some("Microsoft Word - a.doc"), &flat, "a.pdf"), None);
    assert_eq!(title_of_document(Some("Another good title"), &flat, "a.pdf").unwrap(), "Another good title", "the only title that there is");
    // A document without type sizes: the one heading above all others, and not a usual one.
    let leveled = |list: &[(&str, usize)]| -> Vec<Paragraph> { list.iter().map(|(text, level)| Paragraph { text: text.to_string(), heading: (*level > 0).then_some(*level), ..Paragraph::default() }).collect() };
    assert_eq!(title_of_document(None, &leveled(&[("# Rang cà phê ở nhà", 1), ("Văn bản.", 0), ("## Nhiệt", 2)]), "a.md").unwrap(), "Rang cà phê ở nhà");
    assert_eq!(title_of_document(None, &leveled(&[("Introduction", 1), ("Text.", 0), ("Beans", 2)]), "a.docx"), None);
    assert_eq!(title_of_document(None, &leveled(&[("Beans", 1), ("Text.", 0), ("Heat", 1)]), "a.docx"), None);
}
