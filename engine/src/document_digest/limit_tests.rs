//! AC-P24, R1 for the notes of an idea, and an idea with a number that is not in the document.

use super::super::tests::piece;
use super::*;

const LAST: &str = "Nội dung đã được đối chiếu với chính tài liệu; những điều tác giả nêu chưa được kiểm chứng bằng nguồn bên ngoài.";

fn shown(lines: Vec<String>) -> (Vec<String>, Value) {
    let (source, mut knowledge, _) = piece();
    knowledge["limitations"] = json!(lines.into_iter().chain([LAST.to_string()]).collect::<Vec<_>>());
    let document = Document::new(&source, &knowledge);
    let record = choose(&document, &mut knowledge, &[LAST.to_string()]);
    (list(&knowledge, "limitations").iter().filter_map(Value::as_str).map(str::to_string).collect(), record)
}

/// AC-P24: many lines of every step become at most eight, the most important ones, and the rest is in the record.
#[test]
fn a_reader_sees_at_most_eight_limits() {
    let mut lines: Vec<String> = ["Vai trò của đường chỉ là phỏng đoán.", "Nhóm khác gợi ý rằng enzyme gây nâu.", "Cơ chế mất nước do tác giả đề xuất.", "Độ dày lát ảnh hưởng thế nào là giả thuyết.", "Suy luận về hương vị cần nếm thử.", "Gió mạnh có khả năng làm khô bề mặt.", "Màu sắc phụ thuộc mùa vụ.", "Nhiệt kế đặt ở cửa tủ.", "Giá điện cao vào ban ngày."].map(String::from).to_vec();
    lines.extend(["Tóm tắt mâu thuẫn với bảng kết quả về màu.".into(), "Chỉ một giống xoài được sấy.".into(), "Các đoạn được cung cấp không có Bảng 1.".into(), "extraction_0000_u2: Cần trích thêm dòng tiêu đề của bảng.".into()]);
    let written = lines.len();
    let (shown, record) = shown(lines);
    assert_eq!(shown.len(), MOST_LIMITS, "{shown:#?}");
    assert_eq!(shown[0], "Tóm tắt mâu thuẫn với bảng kết quả về màu.");
    assert_eq!(shown[1], "Chỉ một giống xoài được sấy.");
    assert_eq!(shown.last().unwrap(), LAST);
    assert!(shown[MOST_LIMITS - 2].contains("Hình 1"), "the figure that nobody read: {shown:?}");
    assert_eq!(list(&record, "left_out").len() + MOST_LIMITS - 2, written, "every other line is in the record");
}

#[test]
fn a_limit_that_several_steps_found_is_shown_once_and_first() {
    let (shown, _) = shown(vec![
        "Chỉ thử ở một quy mô nhỏ trong tủ sấy.".into(),
        "Chỉ một giống xoài được sấy, không nên suy rộng cho giống khác.".into(),
        "Vì chỉ một giống xoài được sấy nên không suy rộng cho giống khác.".into(),
    ]);
    assert!(shown[0].contains("giống xoài") && shown.iter().filter(|line| line.contains("giống xoài")).count() == 1, "{shown:?}");
}

#[test]
fn the_notes_and_the_text_of_an_idea_do_not_speak_of_the_input() {
    let (source, mut knowledge, _) = piece();
    let unit = &mut knowledge["units"][2];
    unit["summary"] = json!("Lát dày 5 mm được sấy trong tủ (nhiệt độ 45 °C không có trong đoạn được cung cấp).");
    unit["explanation"] = json!("Các đoạn được cung cấp không nêu tốc độ gió; Tg được đo từ −40 đến 60 °C. Tài liệu không ghi tốc độ 1,2 m/s.");
    unit["caveats"] = json!(["Hình 1 không có trong phần văn bản được cung cấp.", "Chỉ một giống xoài được sấy.", "Source review: Cần trích dẫn thêm s000009. Thực tế bảng có đủ ba mức.", "Tỷ lệ này vào khoảng 25:1."]);
    let document = Document::new(&source, &knowledge);
    let record = clean_ideas(&document, &mut knowledge);
    let unit = &knowledge["units"][2];
    assert_eq!(unit["summary"], "Lát dày 5 mm được sấy trong tủ.");
    assert_eq!(unit["explanation"], "Tg được đo từ −40 đến 60 °C.");
    assert_eq!(unit["caveats"], json!(["Chỉ một giống xoài được sấy."]));
    assert_eq!(unit["status"], "source");
    assert_eq!(list(&record, "sentences_taken_out").len(), 7, "{record}");
}

/// A wrong number is never shown as checked, and a right idea is never deleted: the idea stays, uncertain, and names the number.
#[test]
fn an_idea_with_a_number_that_the_document_does_not_have_says_so() {
    let (source, mut knowledge, _) = piece();
    knowledge["units"][3]["summary"] = json!("Ở 45 °C, lát xoài giữ khoảng 91% màu.");
    knowledge["main_conclusion"] = json!("Sấy ở 45 °C giữ 92% màu.");
    // Right, but it stands in another passage than the cited one: it is recorded and the idea stays as it is.
    knowledge["units"][1]["summary"] = json!("Táo sấy hóa nâu nhanh hơn; xoài sấy 18,5 giờ.");
    let before = knowledge.clone();
    let document = Document::new(&source, &knowledge);
    let record = clean_ideas(&document, &mut knowledge);
    let unit = &knowledge["units"][3];
    assert_eq!((&unit["summary"], &unit["status"]), (&before["units"][3]["summary"], &json!("uncertain")));
    assert!(unit["caveats"][0].as_str().unwrap().contains("91%"), "{unit}");
    assert_eq!(knowledge["main_conclusion_status"], "uncertain");
    assert!(knowledge["main_conclusion_caveats"][0].as_str().unwrap().contains("92%"));
    assert_eq!(knowledge["units"][1], before["units"][1]);
    assert_eq!(record["numbers_of_another_passage"], json!([{"id": "u_apple", "numbers": ["18,5 giờ"]}]));
    crate::models::normalize_knowledge(&mut knowledge).unwrap();
}

/// The ideas of the fixture piece are right: nothing in them changes.
#[test]
fn right_ideas_stay_as_they_are() {
    let (source, mut knowledge, _) = piece();
    let before = knowledge.clone();
    let document = Document::new(&source, &knowledge);
    clean_ideas(&document, &mut knowledge);
    assert_eq!(knowledge, before);
}

#[test]
fn a_later_line_of_the_app_takes_the_place_of_a_line_of_the_ai() {
    let mut lines: Vec<Value> = (0..MOST_LIMITS).map(|at| json!(format!("line {at}"))).collect();
    let mut own = 2;
    add_line(&mut lines, "a chart was left out", &mut own);
    add_line(&mut lines, "a chart was left out", &mut own);
    assert_eq!((lines.len(), own), (MOST_LIMITS, 3));
    assert_eq!(lines[MOST_LIMITS - 3..], [json!("line 6"), json!("a chart was left out"), json!("line 7")]);
}

/// F13 of the live run: an idea may not be uncertain without a reason that a reader sees. The app gives one when the only
/// reason was a note about citing. A second pass over the same record changes nothing.
#[test]
fn an_uncertain_idea_always_has_a_reason() {
    for (language, note, words) in [
        ("vi", "Source review: Cần dẫn thêm đoạn nêu mục tiêu ở cuối phần Giới thiệu.", "Một bước kiểm tra có nhận xét"),
        ("en", "Source review: This item should cite the passage with the objective.", "A check had a remark"),
    ] {
        let (source, mut knowledge, _) = piece();
        knowledge["language"] = json!(language);
        for unit in 0..4 {
            knowledge["units"][unit]["status"] = json!("uncertain");
            knowledge["units"][unit]["caveats"] = json!([note]);
        }
        knowledge["units"][1]["caveats"] = json!([note, "Only one variety: xoài."]);
        knowledge["units"][2]["status"] = json!("inference");
        knowledge["units"][3]["evidence"] = json!([]);
        let evidence = knowledge["units"][0]["evidence"].clone();
        knowledge["relationships"] = json!([{"id": "r_1", "label": "leads to", "explanation": "", "status": "uncertain", "caveats": [], "evidence": evidence}]);
        knowledge["main_conclusion_status"] = json!("uncertain");
        knowledge["main_conclusion_caveats"] = json!([note]);
        let document = Document::new(&source, &knowledge);
        let record = clean_ideas(&document, &mut knowledge);
        let notes = |item: &Value, field: &str| list(item, field).iter().filter_map(Value::as_str).map(str::to_string).collect::<Vec<_>>();
        let units = list(&knowledge, "units");
        assert!(matches!(&notes(&units[0], "caveats")[..], [one] if one.starts_with(words)), "{:?}", units[0]["caveats"]);
        assert_eq!(notes(&units[1], "caveats"), ["Only one variety: xoài."], "a reason of the document is enough");
        assert_eq!(notes(&units[2], "caveats"), Vec::<String>::new(), "an inference says by its name what it is");
        assert!(matches!(&notes(&units[3], "caveats")[..], [one] if !one.starts_with(words)), "it has no quoted passage: {:?}", units[3]["caveats"]);
        assert!(matches!(&notes(&knowledge["relationships"][0], "caveats")[..], [one] if one.contains(if language == "vi" { "chưa chứng minh" } else { "do not prove" })), "no review said anything");
        assert!(matches!(&notes(&knowledge, "main_conclusion_caveats")[..], [one] if one.starts_with(words)));
        assert!(units[..2].iter().all(|unit| unit["status"] == "uncertain"));
        assert_eq!(list(&record, "reasons_added").len(), 4, "{record}");
        assert!(!list(&record, "sentences_taken_out").iter().any(|entry| text(entry, "text").is_empty()));
        let first = knowledge.clone();
        let again = clean_ideas(&document, &mut knowledge);
        assert_eq!(knowledge, first, "{language}: a second pass adds nothing");
        assert!(list(&again, "reasons_added").is_empty() && list(&again, "sentences_taken_out").is_empty(), "{again}");
    }
}

/// The note about a wrong number and the lines of the app in the limits come once, however often the pass runs.
#[test]
fn a_second_pass_adds_no_note_and_no_limit_twice() {
    let (source, mut knowledge, _) = piece();
    knowledge["units"][0]["explanation"] = json!("Lát giữ 94,1% màu.");
    knowledge["limitations"] = json!(["Chỉ một giống xoài được sấy.", LAST]);
    let document = Document::new(&source, &knowledge);
    let run = |knowledge: &mut Value| {
        clean_ideas(&document, knowledge);
        choose(&document, knowledge, &[LAST.to_string()]);
    };
    run(&mut knowledge);
    assert_eq!(list(&knowledge["units"][0], "caveats").len(), 1);
    let first = knowledge.clone();
    run(&mut knowledge);
    assert_eq!(knowledge, first);
}

fn cleaned(change: impl FnOnce(&mut Value)) -> (Value, Value) {
    let (source, mut knowledge, _) = piece();
    change(&mut knowledge);
    let document = Document::new(&source, &knowledge);
    let record = clean_ideas(&document, &mut knowledge);
    let first = knowledge.clone();
    clean_ideas(&document, &mut knowledge);
    assert_eq!(knowledge, first, "a second pass changes nothing");
    (knowledge, record)
}

/// F15 of the live runs: a summary that the check takes out whole is never replaced by the title. A line of the explanation that
/// passes stands for it, and when there is none, the reader is sent to the quoted passage.
#[test]
fn a_summary_that_is_taken_out_is_not_replaced_by_the_title() {
    const DENIAL: &str = "Tài liệu không nêu nhiệt độ sấy 45 °C.";
    let (knowledge, record) = cleaned(|knowledge| {
        knowledge["units"][2]["summary"] = json!(DENIAL);
        knowledge["units"][2]["explanation"] = json!("Họ chọn mức đó. Lát sấy ở 45 °C giữ 91,4% màu. Tg được đo từ −40 đến 60 °C.");
        knowledge["units"][3]["summary"] = json!(DENIAL);
        knowledge["units"][3]["explanation"] = json!("");
    });
    let unit = &knowledge["units"][2];
    assert_eq!(unit["summary"], "Lát sấy ở 45 °C giữ 91,4% màu.");
    assert_eq!(unit["explanation"], "Họ chọn mức đó. Tg được đo từ −40 đến 60 °C.");
    let unit = &knowledge["units"][3];
    assert_eq!(unit["summary"], "Xem câu được trích của ý này.");
    assert_eq!(unit["status"], "uncertain");
    assert_eq!(list(&record, "sentences_taken_out").len(), 2, "{record}");
    assert_eq!(record["summaries_replaced"], json!([knowledge["units"][2]["id"], unit["id"]]));
}

/// A sentence that says "they" or "this" after a sentence that was taken out speaks of nothing: it goes as well.
#[test]
fn no_sentence_is_left_without_its_subject() {
    let (knowledge, _) = cleaned(|knowledge| {
        knowledge["units"][2]["explanation"] = json!("Lát dày 5 mm. Tài liệu không nêu nhiệt độ sấy 45 °C của Holm. Vì vậy họ chọn 65 °C. Điều này rút ngắn thời gian. Tg được đo từ −40 đến 60 °C. Họ đo ba lần.");
        knowledge["units"][3]["explanation"] = json!("Tài liệu không nêu nhiệt độ sấy 45 °C. Tác giả cho rằng họ cần thêm mẫu.");
    });
    assert_eq!(knowledge["units"][2]["explanation"], "Lát dày 5 mm. Tg được đo từ −40 đến 60 °C. Họ đo ba lần.");
    assert_eq!(knowledge["units"][3]["explanation"], "Tác giả cho rằng họ cần thêm mẫu.");
}

/// A null result, a claim of a cited work behind a semicolon, and what a cited passage itself calls unknown stay.
#[test]
fn results_that_find_nothing_stay_in_the_ideas() {
    let texts = ["Không thấy khác biệt về màu ở 65 °C.", "Holm và cộng sự chỉ đo đu đủ; không nói về màu của lát xoài."];
    let (knowledge, record) = cleaned(|knowledge| {
        knowledge["units"][2]["explanation"] = json!(texts[0]);
        knowledge["units"][2]["caveats"] = json!([texts[1]]);
    });
    assert_eq!(knowledge["units"][2]["explanation"], texts[0]);
    assert_eq!(knowledge["units"][2]["caveats"], json!([texts[1]]));
    assert_eq!(record["sentences_taken_out"], json!([]));
}

/// "The original passage says that it may help" tells the reader something: these words alone take nothing out.
#[test]
fn a_note_may_name_the_original_passage() {
    let kept = json!(["Đoạn gốc nói rằng nhiệt độ thấp có thể giữ màu.", "Sự giảm màu ở đoạn này là điều tác giả dự đoán."]);
    let (knowledge, _) = cleaned(|knowledge| {
        knowledge["units"][2]["caveats"] = kept.clone();
        knowledge["units"][3]["caveats"] = json!(["Đoạn gốc không nêu nhiệt độ 45 °C.", "Đoạn được cung cấp nói rằng nhiệt độ thấp giữ màu.", "Đoạn này chưa được dẫn làm bằng chứng."]);
    });
    assert_eq!(knowledge["units"][2]["caveats"], kept);
    assert_eq!(knowledge["units"][3]["caveats"], json!([]));
}

/// The first half of a review note speaks of the text of the idea. What follows is kept when it says by itself which part of the
/// document says what; an instruction to the writer is not.
#[test]
fn a_review_note_keeps_what_the_document_says() {
    let (knowledge, _) = cleaned(|knowledge| {
        knowledge["units"][2]["caveats"] = json!([
            "Source review: Phần tóm tắt nêu 45 °C là tốt nhất nhưng không nêu lý do. Phần kết quả cho biết lát sấy ở 65 °C giữ 62,8% màu. Phần này cũng nói lát mỏng khô nhanh hơn. Nên ghi rõ điều này.",
            "Source review: Phần giải thích không nêu lý do. Đặt cạnh số liệu kia, người đọc dễ hiểu nhầm.",
        ]);
    });
    assert_eq!(knowledge["units"][2]["caveats"], json!(["Phần kết quả cho biết lát sấy ở 65 °C giữ 62,8% màu. Phần này cũng nói lát mỏng khô nhanh hơn."]));
}

/// F32: an order to a writer goes and the fact beside it stays, in a note and in a limit.
#[test]
fn a_note_says_the_fact_and_not_the_order() {
    let (knowledge, record) = cleaned(|knowledge| {
        knowledge["units"][2]["caveats"] = json!([
            "Source review: Lát ở 65 °C chỉ giữ 62,8% màu. Mục này không nêu mức nhiệt, nên người đọc dễ hiểu nhầm. Cần ghi rõ mức nhiệt và dẫn chú thích đó.",
            "Source review: Câu “Lát mỏng khô nhanh” cần được giới hạn. Chỉ lát 3 mm khô nhanh hơn.",
            "Tài liệu có nói điều đó, ở câu ngay sau bảng.",
        ]);
    });
    assert_eq!(knowledge["units"][2]["caveats"], json!(["Source review: Lát ở 65 °C chỉ giữ 62,8% màu.", "Chỉ lát 3 mm khô nhanh hơn."]));
    assert_eq!(list(&record, "sentences_taken_out").len(), 4, "{record}");
    let (shown, _) = shown(vec!["Lát ở 65 °C chỉ giữ 62,8% màu, nên cần ghi rõ mức nhiệt.".into(), "Cần nêu rõ hai điểm này cùng nhau.".into()]);
    assert_eq!(shown[0], "Lát ở 65 °C chỉ giữ 62,8% màu.");
    assert_eq!(count(&shown, "cần"), 0, "{shown:?}");
}

/// F37: a limit that lost its first half, or that begins with the second half of a contradiction, says nothing by itself.
#[test]
fn a_limit_stands_alone() {
    let (shown, _) = shown(vec![
        "Về màu của lát xoài, tóm tắt nêu mức giữ màu cao nhất ở 45 °C. Phần kết quả lại nêu 62,8% ở 65 °C. Nội dung giải thích dùng số của phần kết quả.".into(),
        "Bảng 1 lại cho 62,8% ở 65 °C.".into(),
        "Theo các tác giả, điều này khiến không thể suy rộng cho giống khác.".into(),
        "Phần tóm lược cho là màu không đổi, nhưng Bảng 1 lại cho 62,8% ở 65 °C.".into(),
    ]);
    assert_eq!((count(&shown, "lại"), count(&shown, "điều này")), (1, 0), "{shown:?}");
    assert!(shown[0].starts_with("Phần tóm lược"), "{shown:?}");
}

/// F36: "with another unit" is said only of a number that has its own unit where the document has a different one for it.
#[test]
fn a_missing_unit_is_not_another_unit() {
    for (summary, noted) in [
        // The "%" belongs to the next number.
        ("Lát dày 5, 91,4% màu còn lại.", false),
        ("Lát dày 5 cm.", true),
    ] {
        let (knowledge, _) = cleaned(|knowledge| knowledge["units"][2]["summary"] = json!(summary));
        let unit = &knowledge["units"][2];
        assert_eq!(unit["caveats"].to_string().contains("với đơn vị khác"), noted, "{summary}: {}", unit["caveats"]);
        assert_eq!(unit["status"] == "uncertain", noted, "{summary}");
    }
}

/// F36: the reason of the app is true when a review said something that no reader can use.
#[test]
fn the_reason_of_the_app_does_not_accuse_a_right_text() {
    let (knowledge, _) = cleaned(|knowledge| {
        knowledge["units"][2]["status"] = json!("uncertain");
        knowledge["units"][2]["caveats"] = json!(["Source review: Mục này không nêu lý do. Cần trích dẫn thêm s000009."]);
        knowledge["units"][3]["status"] = json!("uncertain");
        knowledge["units"][3]["caveats"] = json!([]);
    });
    assert_eq!(knowledge["units"][2]["caveats"], json!(["Một bước kiểm tra có nhận xét về cách viết hoặc về trích dẫn của ý này; hãy đọc cùng câu được trích."]));
    assert_eq!(knowledge["units"][3]["caveats"], json!(["Các đoạn được trích chưa chứng minh được toàn bộ ý này."]));
}

/// F38: the words at a number are Vietnamese in every text of an idea and a connection, but a quote is copied.
#[test]
fn the_ideas_have_the_words_of_the_output_language() {
    let (knowledge, _) = cleaned(|knowledge| {
        knowledge["units"][2]["title"] = json!("Sấy ở 45 to 65 °C");
        knowledge["units"][2]["summary"] = json!("Tác giả viết “45 to 65 °C”, tức là sấy ở 45 to 65 °C.");
        knowledge["units"][2]["caveats"] = json!(["Chỉ thử ở 45 to 65 °C."]);
        knowledge["relationships"] = json!([{"id": "r1", "label": "mất màu", "explanation": "Nhiệt 45 to 65 °C làm mất màu.", "caveats": [], "status": "source", "evidence": [{"snippet_ids": ["s000005"], "quote": "their colour"}]}]);
    });
    let unit = &knowledge["units"][2];
    assert_eq!((&unit["title"], &unit["caveats"]), (&json!("Sấy ở 45 đến 65 °C"), &json!(["Chỉ thử ở 45 đến 65 °C."])));
    assert_eq!(unit["summary"], "Tác giả viết “45 to 65 °C”, tức là sấy ở 45 đến 65 °C.");
    assert_eq!(knowledge["relationships"][0]["explanation"], "Nhiệt 45 đến 65 °C làm mất màu.");
}

/// F16: "the document does not have this number" is said only of a value that stands nowhere in it. Where the value stands with
/// another unit or sign, the note says that. A direction in other words is only recorded, and so is a word that counts.
#[test]
fn a_note_about_a_number_says_what_is_wrong_with_it() {
    let summaries = [
        ("Lát xoài giữ 94,4% màu.", Some("Tài liệu không ghi 94,4%")),
        ("Gió thổi ở mức 1,2 kPa.", Some("Tài liệu ghi 1,2 kPa với đơn vị khác")),
        ("Hệ số tốc độ là 3,2·10³ ở 45 °C.", Some("Tài liệu ghi 3,2·10³ với dấu âm, dấu dương hoặc số mũ khác")),
        ("Lát xoài được sấy ở nhiệt độ dưới 45 °C.", None),
        ("Có mười hai điều cần nhớ, tám điều về màu.", None),
    ];
    for (summary, note) in summaries {
        let (knowledge, record) = cleaned(|knowledge| knowledge["units"][2]["summary"] = json!(summary));
        let unit = &knowledge["units"][2];
        let first = unit["caveats"][0].as_str().unwrap_or_default();
        match note {
            Some(note) => assert!(first.starts_with(note) && unit["status"] == "uncertain", "{summary}: {unit}"),
            None => assert!(!first.contains("Tài liệu") && unit["status"] == "source", "{summary}: {unit}"),
        }
        let kept = ["numbers_not_in_the_document", "numbers_in_another_form"].map(|name| list(&record, name).len());
        assert_eq!(kept.iter().sum::<usize>(), 1, "every number is in the record: {record}");
        assert_eq!(kept[0] == 1, summary.contains("94,4"), "{record}");
    }
}

/// A note is not lost for a word such as "about", only for a number that the document does not have.
#[test]
fn a_note_with_another_direction_stays() {
    let (knowledge, _) = cleaned(|knowledge| knowledge["units"][2]["caveats"] = json!(["Khoảng 91,4% màu còn lại chỉ đúng cho một giống.", "Khoảng 88% màu còn lại chỉ đúng cho một giống."]));
    assert_eq!(knowledge["units"][2]["caveats"], json!(["Khoảng 91,4% màu còn lại chỉ đúng cho một giống."]));
}

fn count(shown: &[String], words: &str) -> usize {
    shown.iter().filter(|line| line.to_lowercase().contains(words)).count()
}

/// F17 of the live runs: one line for one limit, also when the lines have other words and stand in other groups. The same number
/// or name is a sign that they say the same; so is a limit that every paper of a kind has.
#[test]
fn one_limit_is_one_line() {
    let (shown, record) = shown([
        "Phép thử mù chỉ gồm bốn mẻ của một giống xoài với một mẻ hỏng, nên chưa cho biết phương pháp hoạt động ra sao với giống khác.",
        "Sự khớp với người nếm dựa trên một phép thử với bốn lô của cùng một giống xoài.",
        "Khả năng kiểm soát chất lượng được minh họa bằng một thử nghiệm nhỏ trên 4 mẻ của cùng một giống xoài.",
        "Liên hệ giữa màu và hương vị là suy ra; sự phù hợp được minh họa bằng một phép thử trên bốn lô của một giống xoài.",
        "Phần lớn người nếm trong Mango Panel là người trẻ, nên khả năng khái quát bị hạn chế.",
        "Người nếm của Mango Panel không đại diện cho mọi người, phần lớn là người trẻ.",
        "Mango Panel là một nhóm nhỏ, chỉ gồm người trẻ, không đại diện cho mọi người.",
        "Đây là nghiên cứu quan sát, không xác lập được quan hệ nhân quả.",
        "Các kết quả là mối liên quan, không chứng minh rằng ăn xoài làm ngủ ngon.",
        "Yếu tố nhiễu chưa đo có thể làm ước tính bị chệch.",
        "Có thể còn nhiễu tồn dư và thiên lệch người tình nguyện khỏe mạnh.",
        "Lượng xoài do người tham gia tự khai lúc ban đầu.",
        "Lượng ăn được tự khai và có thể không phản ánh thói quen lâu dài.",
        "Đường cong màu chỉ có trong Hình 1.",
        "Hình dạng các đường sấy chưa được kiểm tra trên Hình 1.",
        "Số liệu trong các hình chưa được kiểm tra.",
    ].map(String::from).to_vec());
    for (words, name) in [("giống xoài", "four batches"), ("người trẻ", "the panel"), ("nhân quả", "no cause"), ("nhiễu", "confounding"), ("tự khai", "self-report")] {
        assert_eq!(count(&shown, words), 1, "{name}: {shown:#?}");
    }
    assert!(count(&shown, "mối liên quan") == 0 && count(&shown, "trong các hình") == 0, "{shown:#?}");
    assert!(shown[shown.len() - 3].contains("Hình 1") && count(&shown, "hình 1") == 2, "what is only drawn stands last, before the lines of the app: {shown:#?}");
    assert!(shown.iter().any(|line| line.contains("nhiễu tồn dư và thiên lệch")), "the line that says more stays: {shown:#?}");
    assert_eq!(list(&record, "left_out").iter().filter(|line| line["why"] == "said_already" || line["why"] == "said_by_the_app").count(), 16 - (shown.len() - 2), "{record:#}");
}

/// The line that stands for the others loses nothing that matters: not its number, and not a contradiction in the document.
#[test]
fn the_shown_line_keeps_the_number_and_the_contradiction() {
    let (shown, record) = shown([
        "Người nếm của Mango Panel là người trẻ, khó khái quát cho mọi người.",
        "65 người nếm của Mango Panel là người trẻ, nên khó khái quát cho mọi người.",
        "Người nếm của Mango Panel là người trẻ, tình nguyện và khỏe mạnh, nên khó khái quát cho mọi người.",
        "Màu của mẻ sấy 65 °C trong Mango Panel chỉ được đánh giá bằng mắt.",
        "Màu của mẻ sấy 65 °C trong Mango Panel được đánh giá khác nhau: tóm tắt không khớp với bảng.",
    ].map(String::from).to_vec());
    assert!(shown.iter().any(|line| line.starts_with("65 người")), "{shown:#?}");
    assert!(shown.iter().any(|line| line.contains("không khớp")) && shown.iter().any(|line| line.contains("bằng mắt")), "{shown:#?}");
    let said = list(&record, "left_out").iter().find(|line| line["why"] == "said_already").unwrap();
    assert!(text(said, "said_by").starts_with("65 người"), "the record says which line stands for it: {record:#}");
}

/// F22: "45 to 65 °C" in a Vietnamese line.
#[test]
fn a_shown_limit_has_the_words_of_the_output_language() {
    let (shown, _) = shown(vec!["Chỉ sấy ở 45 to 65 °C.".into()]);
    assert_eq!(shown[0], "Chỉ sấy ở 45 đến 65 °C.");
}

#[test]
fn a_shared_number_needs_fewer_common_words() {
    let (shown, _) = shown(["Phép thử mù chỉ gồm bốn mẻ.", "Khả năng kiểm soát được minh họa bằng bốn mẻ.", "Người nếm mù chỉ gồm người trẻ, và họ làm việc ở phép đo màu."].map(String::from).to_vec());
    assert_eq!(count(&shown, "bốn mẻ"), 1, "{shown:#?}");
    assert_eq!(count(&shown, "người trẻ"), 1, "{shown:#?}");
}

#[test]
fn what_is_only_drawn_stands_after_the_other_limits() {
    let (shown, _) = shown(["Đường cong màu chỉ có trong Hình 1.", "Nhiệt kế đặt ở cửa tủ."].map(String::from).to_vec());
    assert_eq!(shown[..2], ["Nhiệt kế đặt ở cửa tủ.", "Đường cong màu chỉ có trong Hình 1."]);
}

/// Two limits with a common number or many common words stay two.
#[test]
fn two_limits_stay_two_lines() {
    let lines = ["Chỉ sấy ở 45, 55 và 65 °C.", "Tg chỉ đo trên lát sấy ở 65 °C, nên chưa biết cho nhiệt thấp.", "Tóm tắt và bảng không khớp nhau về độ ẩm của mẻ sấy.", "Vị không được nếm thử.", "Tóm tắt và bảng không khớp nhau về màu ở nhiệt cao."];
    let (shown, _) = shown(lines.map(String::from).to_vec());
    for line in lines {
        assert!(shown.iter().any(|shown| shown == line), "{line}: {shown:#?}");
    }
}
